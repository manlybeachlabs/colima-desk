import Darwin
import Foundation

// fake-kubectl: get pods|services|namespaces, logs, delete pod, port-forward, config current-context.
setvbuf(stdout, nil, _IOLBF, 0)
for fd in 3..<1024 { close(Int32(fd)) } // never hold a caller's pipe open
let kenv = ProcessInfo.processInfo.environment

func kout(_ s: String) { FileHandle.standardOutput.write(Data(s.utf8)) }
func kfail(_ s: String, code: Int32 = 1) -> Never {
    FileHandle.standardError.write(Data((s + "\n").utf8))
    exit(code)
}

struct Opts {
    var namespace: String?
    var all = false
    var output = ""
    var context: String?
    var container: String?
    var tail: Int?
    var follow = false
    var timestamps = false
    var kubeconfig: String?
    var noHeaders = false
    var previous = false
    var address = "127.0.0.1"
    var positional: [String] = []
    var stdin = false
    var tty = false
    /// The words after `--` (the command of `exec`).
    var command: [String] = []
}

func parse(_ args: [String]) -> Opts {
    var o = Opts()
    var i = 0
    func value(_ a: String, _ name: String) -> String {
        if let eq = a.firstIndex(of: "="), a.hasPrefix("--") { return String(a[a.index(after: eq)...]) }
        i += 1
        guard i < args.count else { kfail("error: flag needs an argument: \(name)") }
        return args[i]
    }
    while i < args.count {
        let a = args[i]
        switch true {
        case a == "-A" || a == "--all-namespaces": o.all = true
        case a == "-n" || a == "--namespace" || a.hasPrefix("--namespace="): o.namespace = value(a, "namespace")
        case a == "-o" || a == "--output" || a.hasPrefix("--output="): o.output = value(a, "output")
        case a.hasPrefix("-o") && a.count > 2 && !a.hasPrefix("--"): o.output = String(a.dropFirst(2))
        case a == "--context" || a.hasPrefix("--context="): o.context = value(a, "context")
        case a == "-c" || a == "--container" || a.hasPrefix("--container="): o.container = value(a, "container")
        case a == "--tail" || a.hasPrefix("--tail="): o.tail = Int(value(a, "tail"))
        case a == "-f" || a == "--follow": o.follow = true
        case a == "--timestamps": o.timestamps = true
        case a == "--kubeconfig" || a.hasPrefix("--kubeconfig="): o.kubeconfig = value(a, "kubeconfig")
        case a == "--no-headers": o.noHeaders = true
        case a == "-p" || a == "--previous": o.previous = true
        case a.hasPrefix("--request-timeout="): break
        case a == "--address" || a.hasPrefix("--address="): o.address = value(a, "address")
        case a == "--":
            o.command = Array(args[(i + 1)...])
            return o
        case a == "-i" || a == "--stdin": o.stdin = true
        case a == "-t" || a == "--tty": o.tty = true
        case a == "-it" || a == "-ti": o.stdin = true; o.tty = true
        case a.hasPrefix("-") && a.count > 1: kfail("error: unknown flag: \(a)")
        default: o.positional.append(a)
        }
        i += 1
    }
    return o
}

// MARK: kubeconfig

let opts = parse(Array(CommandLine.arguments.dropFirst()))

func kubeconfigPath() -> String? { opts.kubeconfig ?? kenv["KUBECONFIG"].flatMap { $0.split(separator: ":").first.map(String.init) } }

func realHome() -> String {
    if let pw = getpwuid(getuid()), let dir = pw.pointee.pw_dir { return String(cString: dir) }
    return NSHomeDirectory()
}

func requirePrivate(_ path: String) {
    let std = URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath().path
    let real = URL(fileURLWithPath: realHome() + "/.kube").standardizedFileURL.resolvingSymlinksInPath().path
    if std == real || std.hasPrefix(real + "/") { kfail("fake-kubectl refuses to use the real ~/.kube") }
}

func kubeconfig() -> (current: String?, contexts: Set<String>)? {
    guard let path = kubeconfigPath() else { return nil }
    requirePrivate(path)
    guard let text = try? String(contentsOfFile: path, encoding: .utf8) else { return nil }
    var current: String?
    var names = Set<String>()
    for line in text.components(separatedBy: "\n") {
        if line.hasPrefix("current-context:") { current = line.dropFirst(16).trimmingCharacters(in: .whitespaces) }
        if line.hasPrefix("  name: ") { names.insert(line.dropFirst(8).trimmingCharacters(in: .whitespaces)) }
    }
    return (current, names)
}

// MARK: data

let scenario = kenv["FAKE_KUBE_SCENARIO"] ?? kenv["FAKE_DOCKER_SCENARIO"] ?? "empty"
let stateFile: String = {
    if let k = kubeconfigPath() { return URL(fileURLWithPath: k).deletingLastPathComponent().appendingPathComponent("fake-kube-state.json").path }
    return "/dev/null"
}()

func loadGenerations() -> [String: Int] {
    guard let d = FileManager.default.contents(atPath: stateFile), let j = try? JSONSerialization.jsonObject(with: d) as? [String: Int] else { return [:] }
    return j
}

func saveGenerations(_ g: [String: Int]) {
    if let d = try? JSONSerialization.data(withJSONObject: g) { FileManager.default.createFile(atPath: stateFile, contents: d) }
}

func hex(_ seed: String, _ n: Int) -> String {
    var h: UInt64 = 1469598103934665603
    for b in seed.utf8 { h = (h ^ UInt64(b)) &* 1099511628211 }
    var out = ""
    var x = h
    let alphabet = Array("bcdfghjklmnpqrstvwxz2456789")
    for _ in 0..<n { out.append(alphabet[Int(x % UInt64(alphabet.count))]); x = x / 7 &+ h &* 31 }
    return out
}

/// The pods of DeskFakes' k8s-on world (`World+Kube.swift`): k3s system pods and a small app (two web replicas, a crash-looping api, redis-0).
/// `name` is the pod's name until it is deleted; a replaced pod of a ReplicaSet gets `<base>-<hash>`, a StatefulSet's keeps its name.
struct PodSpec {
    var ns: String; var base: String; var name: String; var image: String; var ports: [Int]; var replicaSet: Bool; var ageHours: Double; var app: String
    var crashLoop = false
    /// A Job's pod that finished (k3s's helm installs): phase Succeeded, its container terminated with Completed.
    var completed = false
    var restarts: Int { crashLoop ? 4 : 0 }
}

let podSpecs: [PodSpec] = [
    PodSpec(ns: "kube-system", base: "coredns-ccb96694c", name: "coredns-ccb96694c-7xk2p", image: "rancher/mirrored-coredns-coredns:1.12.3", ports: [53], replicaSet: true, ageHours: 24, app: "coredns"),
    PodSpec(ns: "kube-system", base: "local-path-provisioner-5cf85fd84d", name: "local-path-provisioner-5cf85fd84d-9wq4z", image: "rancher/local-path-provisioner:v0.0.31", ports: [], replicaSet: true, ageHours: 24, app: "local-path-provisioner"),
    PodSpec(ns: "kube-system", base: "metrics-server-5985cbc9d7", name: "metrics-server-5985cbc9d7-k8m2d", image: "rancher/mirrored-metrics-server:v0.8.0", ports: [10250], replicaSet: true, ageHours: 24, app: "metrics-server"),
    PodSpec(ns: "kube-system", base: "traefik-57b79cf995", name: "traefik-57b79cf995-hq9vl", image: "rancher/mirrored-library-traefik:3.3.6", ports: [80, 443], replicaSet: true, ageHours: 24, app: "traefik"),
    // k3s's helm installs: Jobs whose pods finished (the Pods page folds them, owner's last notes T2).
    PodSpec(ns: "kube-system", base: "helm-install-traefik-crd", name: "helm-install-traefik-crd-6kq7v", image: "rancher/klipper-helm:v0.9.3", ports: [], replicaSet: false, ageHours: 24, app: "helm-install-traefik-crd", completed: true),
    PodSpec(ns: "kube-system", base: "helm-install-traefik", name: "helm-install-traefik-9xw2d", image: "rancher/klipper-helm:v0.9.3", ports: [], replicaSet: false, ageHours: 24, app: "helm-install-traefik", completed: true),
    PodSpec(ns: "default", base: "web-7d4b9c8f6d", name: "web-7d4b9c8f6d-2xkqj", image: "nginx:1.27", ports: [8080], replicaSet: true, ageHours: 24, app: "web"),
    PodSpec(ns: "default", base: "web-7d4b9c8f6d", name: "web-7d4b9c8f6d-q8w7n", image: "nginx:1.27", ports: [8080], replicaSet: true, ageHours: 24, app: "web"),
    PodSpec(ns: "default", base: "api-5f6c7b8d9", name: "api-5f6c7b8d9-lm3np", image: "node:22-alpine", ports: [3000], replicaSet: true, ageHours: 24, app: "api", crashLoop: true),
    PodSpec(ns: "default", base: "redis", name: "redis-0", image: "redis:7", ports: [6379], replicaSet: false, ageHours: 24, app: "redis"),
]

struct Pod { var spec: PodSpec; var name: String; var key: String; var generation: Int }

func pods() -> [Pod] {
    guard !["empty", "no-colima", "all-stopped", "error"].contains(scenario) else { return [] }
    let gens = loadGenerations()
    return podSpecs.map { s in
        let key = s.ns + "/" + s.name
        let g = gens[key] ?? 0
        let name = g == 0 || !s.replicaSet ? s.name : "\(s.base)-\(hex(key + "-\(g)", 5))"
        return Pod(spec: s, name: name, key: key, generation: g)
    }
}

let now = Date()
func iso(_ d: Date) -> String {
    let f = ISO8601DateFormatter(); f.formatOptions = [.withInternetDateTime]; return f.string(from: d)
}

func podJSON(_ p: Pod) -> [String: Any] {
    // A replaced pod was created when its predecessor was deleted (kept in the state file), so its age grows like a real one.
    let replacedAt = loadGenerations()["created:" + p.key].map { Date(timeIntervalSince1970: Double($0)) }
    let created = p.generation > 0 ? (replacedAt ?? now) : now.addingTimeInterval(-3600 * p.spec.ageHours)
    let ip = "10.42.0.\(10 + (podSpecs.firstIndex { $0.ns + "/" + $0.name == p.key } ?? 0) + p.generation)"
    let cname = p.spec.app
    let ready = !p.spec.crashLoop && !p.spec.completed
    return [
        "apiVersion": "v1", "kind": "Pod",
        "metadata": [
            "name": p.name, "namespace": p.spec.ns, "uid": hex(p.name + "uid", 8) + "-0000-4000-8000-000000000001",
            "creationTimestamp": iso(created), "resourceVersion": "\(1000 + p.generation)",
            "labels": p.spec.replicaSet ? ["app": p.spec.app, "pod-template-hash": String(p.spec.base.split(separator: "-").last ?? "")] : ["app": p.spec.app],
            "ownerReferences": [["apiVersion": p.spec.completed ? "batch/v1" : "apps/v1", "kind": p.spec.completed ? "Job" : (p.spec.replicaSet ? "ReplicaSet" : "StatefulSet"),
                                 "name": p.spec.base, "controller": true]],
        ] as [String: Any],
        "spec": [
            "containers": [["name": cname, "image": p.spec.image, "imagePullPolicy": "IfNotPresent", "ports": p.spec.ports.map { ["containerPort": $0, "protocol": "TCP"] }]],
            "nodeName": "colima", "restartPolicy": "Always", "serviceAccountName": "default",
        ] as [String: Any],
        "status": [
            "phase": p.spec.completed ? "Succeeded" : "Running", "podIP": ip, "hostIP": "192.168.5.2", "startTime": iso(created),
            "podIPs": [["ip": ip]],
            "conditions": [["type": "Ready", "status": ready ? "True" : "False"], ["type": "ContainersReady", "status": ready ? "True" : "False"], ["type": "PodScheduled", "status": "True"]],
            "containerStatuses": [["name": cname, "ready": ready, "restartCount": p.spec.restarts, "image": p.spec.image, "started": ready,
                                   "state": p.spec.completed ? ["terminated": ["exitCode": 0, "reason": "Completed", "finishedAt": iso(created.addingTimeInterval(40))]] as [String: Any]
                                       : ready ? ["running": ["startedAt": iso(created.addingTimeInterval(5))]] as [String: Any]
                                       : ["waiting": ["reason": "CrashLoopBackOff", "message": "back-off 5m0s restarting failed container"]] as [String: Any]]],
        ] as [String: Any],
    ]
}

/// The services of DeskFakes' k8s-on world. Ports: (name, port, targetPort, nodePort, protocol).
struct SvcSpec {
    var ns: String; var name: String; var type: String; var ip: String; var ports: [(String, Int, String, Int?, String)]; var selector: [String: String]
    var externalIP: String?
}
let svcSpecs: [SvcSpec] = [
    SvcSpec(ns: "default", name: "kubernetes", type: "ClusterIP", ip: "10.43.0.1", ports: [("https", 443, "6443", nil, "TCP")], selector: [:]),
    SvcSpec(ns: "default", name: "web", type: "NodePort", ip: "10.43.12.7", ports: [("", 80, "8080", 30080, "TCP")], selector: ["app": "web"]),
    SvcSpec(ns: "default", name: "api", type: "ClusterIP", ip: "10.43.40.2", ports: [("", 3000, "3000", nil, "TCP")], selector: ["app": "api"]),
    SvcSpec(ns: "default", name: "redis", type: "ClusterIP", ip: "None", ports: [("", 6379, "6379", nil, "TCP")], selector: ["app": "redis"]),
    SvcSpec(ns: "kube-system", name: "kube-dns", type: "ClusterIP", ip: "10.43.0.10", ports: [("dns", 53, "53", nil, "UDP"), ("dns-tcp", 53, "53", nil, "TCP")], selector: ["k8s-app": "kube-dns"]),
    SvcSpec(ns: "kube-system", name: "traefik", type: "LoadBalancer", ip: "10.43.88.1", ports: [("web", 80, "web", 31080, "TCP")], selector: ["app": "traefik"], externalIP: "192.168.5.15"),
]

/// Services not deleted (a deleted one is kept in the state file as `svc:<ns>/<name>`).
func services() -> [SvcSpec] {
    guard !pods().isEmpty else { return [] }
    let gens = loadGenerations()
    return svcSpecs.filter { gens["svc:\($0.ns)/\($0.name)"] == nil }
}

func svcJSON(_ s: SvcSpec) -> [String: Any] {
    var status: [String: Any] = ["loadBalancer": [String: Any]()]
    if let ip = s.externalIP { status = ["loadBalancer": ["ingress": [["ip": ip]]]] }
    var spec: [String: Any] = [
        "type": s.type, "clusterIP": s.ip, "clusterIPs": [s.ip], "sessionAffinity": "None",
        "ports": s.ports.map { port -> [String: Any] in
            var d: [String: Any] = ["port": port.1, "protocol": port.4, "targetPort": Int(port.2).map { $0 as Any } ?? port.2]
            if !port.0.isEmpty { d["name"] = port.0 }
            if let node = port.3 { d["nodePort"] = node }
            return d
        },
    ]
    if !s.selector.isEmpty { spec["selector"] = s.selector }
    return ["apiVersion": "v1", "kind": "Service",
            "metadata": ["name": s.name, "namespace": s.ns, "uid": hex(s.name + "svc", 8) + "-0000-4000-8000-000000000002",
                         "creationTimestamp": iso(now.addingTimeInterval(-3600 * 24)), "resourceVersion": "200"] as [String: Any],
            "spec": spec, "status": status]
}

func nsJSON(_ n: String) -> [String: Any] {
    ["apiVersion": "v1", "kind": "Namespace",
     "metadata": ["name": n, "uid": hex(n + "ns", 8) + "-0000-4000-8000-000000000003", "creationTimestamp": iso(now.addingTimeInterval(-3600 * 96)),
                  "labels": ["kubernetes.io/metadata.name": n], "resourceVersion": "10"] as [String: Any],
     "spec": ["finalizers": ["kubernetes"]], "status": ["phase": "Active"]]
}

func namespaces() -> [String] {
    pods().isEmpty ? [] : ["default", "kube-system"]
}

func age(_ seconds: TimeInterval) -> String {
    let s = Int(seconds)
    if s < 120 { return "\(s)s" }
    if s < 7200 { return "\(s / 60)m" }
    if s < 172800 { return "\(s / 3600)h" }
    return "\(s / 86400)d"
}

func table(_ rows: [[String]]) {
    var widths = [Int](repeating: 0, count: rows.first?.count ?? 0)
    for r in rows { for (i, c) in r.enumerated() { widths[i] = max(widths[i], c.count) } }
    for r in rows {
        let line = r.enumerated().map { $0 == r.count - 1 ? $1 : $1.padding(toLength: widths[$0] + 3, withPad: " ", startingAt: 0) }.joined()
        kout(line + "\n")
    }
}

func resourceKind(_ s: String) -> String? {
    switch s {
    case "pod", "pods", "po": return "pods"
    case "service", "services", "svc": return "services"
    case "namespace", "namespaces", "ns": return "namespaces"
    default: return nil
    }
}

func connectOrFail() {
    if scenario == "error" { kfail("Unable to connect to the server: dial tcp 127.0.0.1:6443: connect: connection refused") }
    guard let cfg = kubeconfig() else {
        kfail("The connection to the server localhost:8080 was refused - did you specify the right host or port?")
    }
    let ctx = opts.context ?? cfg.current
    if let c = opts.context, !cfg.contexts.contains(c) { kfail("error: context \"\(c)\" does not exist") }
    if ctx == nil { kfail("error: current-context is not set") }
    if pods().isEmpty {
        kfail("The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port?")
    }
}

// MARK: commands

let words = opts.positional
guard let verb = words.first else {
    kout("kubectl controls the Kubernetes cluster manager (fake).\n")
    exit(0)
}

func listNamespace() -> String? { opts.all ? nil : (opts.namespace ?? "default") }

switch verb {
case "version":
    kout("Client Version: v1.33.4\nKustomize Version: v5.6.0\n")
case "config":
    guard words.count >= 2 else { kfail("error: no subcommand") }
    switch words[1] {
    case "current-context":
        guard let cfg = kubeconfig() else { kfail("error: current-context is not set") }
        if let c = opts.context { kout(c + "\n") }
        else if let c = cfg.current { kout(c + "\n") }
        else { kfail("error: current-context is not set") }
    case "get-contexts":
        guard let cfg = kubeconfig() else { kfail("error: no kubeconfig") }
        table([["CURRENT", "NAME"]] + cfg.contexts.sorted().map { [$0 == cfg.current ? "*" : "", $0] })
    default: kfail("error: unknown config subcommand \(words[1])")
    }
case "get":
    connectOrFail()
    guard words.count >= 2, let kind = resourceKind(words[1]) else { kfail("error: the server doesn't have a resource type \"\(words.count > 1 ? words[1] : "")\"") }
    let ns = listNamespace()
    let name = words.count > 2 ? words[2] : nil
    var items: [[String: Any]] = []
    var rows: [[String]] = []
    switch kind {
    case "pods":
        for p in pods() where ns == nil || p.spec.ns == ns {
            if let name, p.name != name { continue }
            items.append(podJSON(p))
            let a = age(now.timeIntervalSince(now.addingTimeInterval(-3600 * p.spec.ageHours + Double(p.generation) * 3600 * p.spec.ageHours)))
            rows.append((ns == nil ? [p.spec.ns] : []) + [p.name, p.spec.crashLoop ? "0/1" : "1/1", p.spec.crashLoop ? "CrashLoopBackOff" : "Running", "\(p.spec.restarts)", a])
        }
        if !opts.noHeaders && opts.output.isEmpty { rows.insert((ns == nil ? ["NAMESPACE"] : []) + ["NAME", "READY", "STATUS", "RESTARTS", "AGE"], at: 0) }
    case "services":
        for s in services() where ns == nil || s.ns == ns {
            if let name, s.name != name { continue }
            items.append(svcJSON(s))
            let ports = s.ports.map { "\($0.1)\($0.3.map { ":\($0)" } ?? "")/\($0.4)" }.joined(separator: ",")
            rows.append((ns == nil ? [s.ns] : []) + [s.name, s.type, s.ip, s.externalIP ?? "<none>", ports, "24h"])
        }
        if !opts.noHeaders && opts.output.isEmpty { rows.insert((ns == nil ? ["NAMESPACE"] : []) + ["NAME", "TYPE", "CLUSTER-IP", "EXTERNAL-IP", "PORT(S)", "AGE"], at: 0) }
    default:
        for n in namespaces() {
            if let name, n != name { continue }
            items.append(nsJSON(n))
            rows.append([n, "Active", "4d"])
        }
        if !opts.noHeaders && opts.output.isEmpty { rows.insert(["NAME", "STATUS", "AGE"], at: 0) }
    }
    if let name, items.isEmpty {
        kfail("Error from server (NotFound): \(kind) \"\(name)\" not found")
    }
    switch opts.output {
    case "json":
        let obj: Any = name != nil ? items[0] : ["apiVersion": "v1", "kind": "List", "items": items, "metadata": ["resourceVersion": ""]] as [String: Any]
        let d = (try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])) ?? Data()
        kout(String(decoding: d, as: UTF8.self) + "\n")
    case "name":
        let prefix = kind == "pods" ? "pod" : kind == "services" ? "service" : "namespace"
        for i in items { kout("\(prefix)/\((i["metadata"] as? [String: Any])?["name"] ?? "")\n") }
    case "":
        if items.isEmpty { FileHandle.standardError.write(Data("No resources found\(ns.map { " in \($0) namespace." } ?? ".")\n".utf8)) } else { table(rows) }
    default: kfail("error: unable to match a printer suitable for the output format \"\(opts.output)\"")
    }
case "logs":
    connectOrFail()
    guard words.count >= 2 else { kfail("error: expected 'logs [-f] [-p] (POD | TYPE/NAME) [-c CONTAINER]'") }
    let ns = opts.namespace ?? "default"
    var target = words[1]
    if target.hasPrefix("pod/") { target.removeFirst(4) }
    guard let pod = pods().first(where: { $0.name == target && $0.spec.ns == ns }) else {
        kfail("Error from server (NotFound): pods \"\(target)\" not found")
    }
    if let c = opts.container, c != pod.spec.app { kfail("Error from server (BadRequest): container \(c) is not valid for pod \(pod.name)") }
    if opts.follow && opts.previous { kfail("error: only one of follow (-f) or previous (-p) is allowed") }
    if opts.previous && !pod.spec.crashLoop {
        kfail("Error from server (BadRequest): previous terminated container \"\(pod.spec.app)\" in pod \"\(pod.name)\" not found")
    }
    var lines = (0..<20).map { i -> String in
        let t = iso(now.addingTimeInterval(Double(i - 20) * 30))
        let text = pod.spec.app == "web" ? "10.42.0.1 - - [05/Dec/2026:10:00:\(String(format: "%02d", i)) +0000] \"GET / HTTP/1.1\" 200 615" : "level=info msg=\"handled request\" id=\(i) pod=\(pod.name)"
        return opts.timestamps ? "\(t) \(text)" : text
    }
    if let t = opts.tail { lines = Array(lines.suffix(max(0, t))) }
    for l in lines { kout(l + "\n") }
    if opts.follow {
        var n = 20
        while true {
            sleep(1)
            kout((opts.timestamps ? iso(Date()) + " " : "") + "level=info msg=\"handled request\" id=\(n) pod=\(pod.name)\n")
            n += 1
        }
    }
case "delete":
    connectOrFail()
    guard words.count >= 3, let kind = resourceKind(words[1]), kind != "namespaces" else { kfail("error: only `delete pod|service NAME...` is supported by the fake") }
    let ns = opts.namespace ?? "default"
    var gens = loadGenerations()
    var failed = false
    if kind == "services" {
        for name in words.dropFirst(2) {
            if services().contains(where: { $0.name == name && $0.ns == ns }) {
                gens["svc:\(ns)/\(name)"] = 1
                saveGenerations(gens)
                kout("service \"\(name)\" deleted\n")
            } else {
                FileHandle.standardError.write(Data("Error from server (NotFound): services \"\(name)\" not found\n".utf8))
                failed = true
            }
        }
        exit(failed ? 1 : 0)
    }
    for name in words.dropFirst(2) {
        if let p = pods().first(where: { $0.name == name && $0.spec.ns == ns }) {
            gens[p.key] = p.generation + 1
            gens["created:" + p.key] = Int(Date().timeIntervalSince1970)
            saveGenerations(gens)
            kout("pod \"\(name)\" deleted\n")
        } else {
            FileHandle.standardError.write(Data("Error from server (NotFound): pods \"\(name)\" not found\n".utf8))
            failed = true
        }
    }
    exit(failed ? 1 : 0)
case "port-forward":
    connectOrFail()
    guard words.count >= 3 else { kfail("error: TYPE/NAME and list of ports are required for port-forward") }
    let ns = opts.namespace ?? "default"
    var target = words[1]
    var kindWord = "pod"
    if let slash = target.firstIndex(of: "/") { kindWord = String(target[..<slash]); target = String(target[target.index(after: slash)...]) }
    switch kindWord {
    case "svc", "service":
        guard let service = services().first(where: { $0.name == target && $0.ns == ns }) else { kfail("Error from server (NotFound): services \"\(target)\" not found") }
        // The real kubectl on a service without a selector (like `kubernetes`), as the owner met it (T5).
        if service.selector.isEmpty {
            kfail("error: cannot attach to *v1.Service: invalid service '\(target)': Service is defined without a selector")
        }
        for spec in words.dropFirst(2) {
            let remote = spec.split(separator: ":").last.map(String.init) ?? spec
            if let port = Int(remote), !service.ports.contains(where: { $0.1 == port }) {
                kfail("error: Service \(target) does not have a service port \(port)")
            }
        }
    case "pod", "po", "pods":
        guard pods().contains(where: { $0.name == target && $0.spec.ns == ns }) else { kfail("Error from server (NotFound): pods \"\(target)\" not found") }
    default: kfail("error: unsupported resource \(kindWord)")
    }
    let portSpecs = words.dropFirst(2)
    var listeners: [(Int32, Int)] = []
    for spec in portSpecs {
        let parts = spec.split(separator: ":").map(String.init)
        guard let remote = Int(parts.last ?? ""), let local = parts.count > 1 ? Int(parts[0]) : Int(parts[0]) else { kfail("error: invalid port \(spec)") }
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        var yes: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        var addr = sockaddr_in()
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = in_port_t(UInt16(local).bigEndian)
        addr.sin_addr.s_addr = inet_addr(opts.address == "localhost" ? "127.0.0.1" : opts.address)
        let ok = withUnsafePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } }
        guard ok == 0, listen(fd, 16) == 0 else {
            kfail("error: unable to listen on port \(local): Listeners failed to create with the following errors: [unable to create listener: Error listen tcp4 \(opts.address):\(local): bind: address already in use]")
        }
        // The real kubectl takes 0.1 to 0.5 s to reach the pod before it says "Forwarding from" (seen on k3s, phase M5): the page's reads of the
        // forwards overlap that start, which raced a new forward out of the list (kube-engine-S25). FAKE_KUBECTL_FORWARD_DELAY_MS overrides the 300 ms.
        let delay = ProcessInfo.processInfo.environment["FAKE_KUBECTL_FORWARD_DELAY_MS"].flatMap { Int($0) } ?? 300
        if delay > 0 { usleep(useconds_t(delay * 1000)) }
        kout("Forwarding from \(opts.address):\(local) -> \(remote)\n")
        if opts.address == "127.0.0.1" { kout("Forwarding from [::1]:\(local) -> \(remote)\n") }
        listeners.append((fd, local))
    }
    signal(SIGPIPE, SIG_IGN)
    for (fd, local) in listeners {
        let t = Thread {
            while true {
                let c = accept(fd, nil, nil)
                if c < 0 { continue }
                kout("Handling connection for \(local)\n")
                var buf = [UInt8](repeating: 0, count: 4096)
                _ = read(c, &buf, buf.count)
                let body = "fake-kubectl port-forward to \(target)\n"
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)"
                _ = resp.withCString { write(c, $0, strlen($0)) }
                close(c)
            }
        }
        t.start()
    }
    signal(SIGINT, SIG_DFL)
    signal(SIGTERM, SIG_DFL)
    while true { sleep(3600) }
case "top":
    // `kubectl top pod NAME -n NS`: k3s ships metrics-server, but the fake answers like a cluster without it unless FAKE_KUBECTL_METRICS=1
    // (the calm "Stats need metrics-server" line is the state a person meets first on a new cluster).
    connectOrFail()
    guard words.count >= 2, resourceKind(words[1]) == "pods" else { kfail("error: only `top pod` is supported by the fake") }
    guard kenv["FAKE_KUBECTL_METRICS"] == "1" else { kfail("error: Metrics API not available") }
    let ns = opts.namespace ?? "default"
    let chosen = pods().filter { $0.spec.ns == ns && (words.count < 3 || $0.name == words[2]) }
    if words.count >= 3, chosen.isEmpty { kfail("Error from server (NotFound): pods \"\(words[2])\" not found") }
    var rows: [[String]] = opts.noHeaders ? [] : [["NAME", "CPU(cores)", "MEMORY(bytes)"]]
    for p in chosen {
        if p.spec.crashLoop { kfail("error: metrics not available yet") }
        rows.append([p.name, "\(2 + p.name.count % 9)m", "\(8 + p.name.count % 40)Mi"])
    }
    table(rows)
case "exec":
    // `kubectl exec -it POD -n NS [-c C] -- CMD`: a tiny shell that echoes what is typed (the tty echoes it) and ends on exit.
    connectOrFail()
    guard words.count >= 2 else { kfail("error: expected 'exec (POD | TYPE/NAME) [-c CONTAINER] [flags] -- COMMAND [args...]'") }
    let ns = opts.namespace ?? "default"
    var target = words[1]
    if target.hasPrefix("pod/") { target.removeFirst(4) }
    guard let pod = pods().first(where: { $0.name == target && $0.spec.ns == ns }) else { kfail("Error from server (NotFound): pods \"\(target)\" not found") }
    if pod.spec.crashLoop { kfail("error: unable to upgrade connection: container not found (\"\(pod.spec.app)\")") }
    guard !opts.command.isEmpty else { kfail("error: you must specify at least one command for the container") }
    kout("/ # ")
    while let line = readLine() {
        let text = line.trimmingCharacters(in: .whitespaces)
        if text == "exit" { exit(0) }
        if text == "hostname" { kout(pod.name + "\n") } else if text.hasPrefix("echo ") { kout(String(text.dropFirst(5)) + "\n") }
        else if !text.isEmpty { kout("sh: \(text.split(separator: " ").first ?? ""): not found\n") }
        kout("/ # ")
    }
default:
    kfail("error: unknown command \"\(verb)\" for \"kubectl\"")
}
