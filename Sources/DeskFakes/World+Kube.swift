import DeskKit
import Foundation

// Kubernetes: k3s system pods plus a small app in k8s-on; port forwards.
extension World {
    static func k8sPods() -> [Pod] {
        func pod(_ ns: String, _ name: String, _ phase: String = "Running", ready: Int = 1, total: Int = 1, restarts: Int = 0, app: String) -> Pod {
            Pod(namespace: ns, name: name, phase: phase, ready: ready, total: total, restarts: restarts, created: Fake.ago(86_400), node: "colima",
                ip: "10.42.0.\(name.count)", containers: [app], labels: ["app": app])
        }
        return [
            pod("kube-system", "coredns-ccb96694c-7xk2p", app: "coredns"),
            pod("kube-system", "local-path-provisioner-5cf85fd84d-9wq4z", app: "local-path-provisioner"),
            pod("kube-system", "metrics-server-5985cbc9d7-k8m2d", app: "metrics-server"),
            pod("kube-system", "traefik-57b79cf995-hq9vl", app: "traefik"),
            // k3s's helm installs: Jobs whose pods finished (the Pods page folds them, owner's last notes T2), as the fake kubectl's.
            pod("kube-system", "helm-install-traefik-crd-6kq7v", "Succeeded", ready: 0, app: "helm-install-traefik-crd"),
            pod("kube-system", "helm-install-traefik-9xw2d", "Succeeded", ready: 0, app: "helm-install-traefik"),
            pod("default", "web-7d4b9c8f6d-2xkqj", app: "web"),
            pod("default", "web-7d4b9c8f6d-q8w7n", app: "web"),
            pod("default", "api-5f6c7b8d9-lm3np", ready: 0, restarts: 4, app: "api").with(phase: "CrashLoopBackOff"),
            pod("default", "redis-0", app: "redis"),
        ]
    }

    static func k8sServices() -> [KubeService] {
        [
            KubeService(namespace: "default", name: "kubernetes", clusterIP: "10.43.0.1", ports: [KubeServicePort(name: "https", port: 443, targetPort: "6443")], created: Fake.ago(86_400)),
            KubeService(namespace: "default", name: "web", type: "NodePort", clusterIP: "10.43.12.7", ports: [KubeServicePort(port: 80, targetPort: "8080", nodePort: 30080)],
                        created: Fake.ago(86_400), selector: ["app": "web"]),
            KubeService(namespace: "default", name: "api", clusterIP: "10.43.40.2", ports: [KubeServicePort(port: 3000, targetPort: "3000")], created: Fake.ago(86_400), selector: ["app": "api"]),
            KubeService(namespace: "default", name: "redis", clusterIP: "None", ports: [KubeServicePort(port: 6379, targetPort: "6379")], created: Fake.ago(86_400), selector: ["app": "redis"]),
            KubeService(namespace: "kube-system", name: "kube-dns", clusterIP: "10.43.0.10",
                        ports: [KubeServicePort(name: "dns", port: 53, targetPort: "53", proto: "UDP"), KubeServicePort(name: "dns-tcp", port: 53, targetPort: "53")],
                        created: Fake.ago(86_400), selector: ["k8s-app": "kube-dns"]),
            KubeService(namespace: "kube-system", name: "traefik", type: "LoadBalancer", clusterIP: "10.43.88.1", externalIP: "192.168.5.15",
                        ports: [KubeServicePort(name: "web", port: 80, targetPort: "web", nodePort: 31080)], created: Fake.ago(86_400), selector: ["app": "traefik"]),
        ]
    }

    func kubeIndex(_ machine: String) throws -> Int {
        let m = try running(machine)
        guard machines[m].machine.kubernetes else {
            throw DeskError(.kubernetesOff, "Kubernetes is off on \(machine)", recovery: "Turn Kubernetes on: cdesk machines edit \(machine) --kubernetes")
        }
        return m
    }

    func kubeNamespaces(_ machine: String) throws -> [String] {
        let m = try kubeIndex(machine)
        return Set(machines[m].pods.map(\.namespace) + machines[m].services.map(\.namespace)).sorted()
    }

    func kubePods(_ machine: String, _ namespace: String?) throws -> [Pod] {
        machines[try kubeIndex(machine)].pods.filter { namespace == nil || $0.namespace == namespace }
    }

    func kubeServices(_ machine: String, _ namespace: String?) throws -> [KubeService] {
        machines[try kubeIndex(machine)].services.filter { namespace == nil || $0.namespace == namespace }
    }

    func kubeDelete(_ machine: String, _ kind: KubeObjectKind, _ namespace: String, _ name: String) throws {
        let m = try kubeIndex(machine)
        switch kind {
        case .pod:
            guard let index = machines[m].pods.firstIndex(where: { $0.namespace == namespace && $0.name == name }) else { throw DeskError(.invalidInput, "No pod \(namespace)/\(name)") }
            // A real cluster replaces a pod its controller owns at once (seen on the real tools, M4r; fake-kubectl does the same): a StatefulSet's
            // keeps its name (`redis-0`), a ReplicaSet's gets a new suffix. Every pod of this world has a controller.
            var replacement = machines[m].pods[index]
            if name.range(of: #"-[0-9]+$"#, options: .regularExpression) == nil, let dash = name.lastIndex(of: "-") {
                replacement.name = String(name[..<dash]) + "-" + String(Fake.id(name + "-replaced").prefix(5))
            }
            replacement.created = Date()
            replacement.restarts = 0
            machines[m].pods[index] = replacement
        case .service:
            guard machines[m].services.contains(where: { $0.namespace == namespace && $0.name == name }) else { throw DeskError(.invalidInput, "No service \(namespace)/\(name)") }
            machines[m].services.removeAll { $0.namespace == namespace && $0.name == name }
        }
    }

    func kubePortForward(_ machine: String, _ namespace: String, _ service: String, _ remotePort: Int, _ localPort: Int?) throws -> PortForward {
        let m = try kubeIndex(machine)
        guard let found = machines[m].services.first(where: { $0.namespace == namespace && $0.name == service }) else {
            throw DeskError(.invalidInput, "No service \(namespace)/\(service)")
        }
        // kubectl's own words for a service without a selector (like `kubernetes`), as the owner met them (T5).
        if found.selector.isEmpty {
            throw DeskError(.commandFailed, "cannot attach to *v1.Service: invalid service '\(service)': Service is defined without a selector")
        }
        let port = localPort ?? { nextLocalPort += 1; return nextLocalPort }()
        let forward = PortForward(id: "pf-\(portForwards.count + 1)-\(port)", machine: machine, namespace: namespace, service: service, localPort: port, remotePort: remotePort)
        portForwards.append(forward)
        return forward
    }

    func kubeStopPortForward(_ id: String) throws {
        try check()
        guard portForwards.contains(where: { $0.id == id }) else { throw DeskError(.invalidInput, "No port forward \(id)") }
        portForwards.removeAll { $0.id == id }
    }

    func kubePortForwards() throws -> [PortForward] {
        try check()
        return portForwards
    }
}

extension Pod {
    func with(phase: String) -> Pod {
        var copy = self
        copy.phase = phase
        return copy
    }
}

extension KubeClient {
    public static func fake(_ world: World) -> Self {
        KubeClient(
            namespaces: { try await world.kubeNamespaces($0) },
            pods: { try await world.kubePods($0, $1) },
            services: { try await world.kubeServices($0, $1) },
            logs: { machine, namespace, pod, _ in
                world.stream { continuation in
                    guard try await world.kubePods(machine, namespace).contains(where: { $0.name == pod }) else { throw DeskError(.invalidInput, "No pod \(namespace)/\(pod)") }
                    for n in 0..<50 { continuation.yield(World.logLine(pod, n)) }
                }
            },
            logsTail: { machine, namespace, pod, _, tail, _ in
                world.stream { continuation in
                    guard try await world.kubePods(machine, namespace).contains(where: { $0.name == pod }) else { throw DeskError(.invalidInput, "No pod \(namespace)/\(pod)") }
                    for n in 0..<50 where n >= 50 - (tail ?? 50) { continuation.yield(World.logLine(pod, n)) }
                }
            },
            delete: { try await world.kubeDelete($0, $1, $2, $3) },
            portForward: { try await world.kubePortForward($0, $1, $2, $3, $4) },
            stopPortForward: { try await world.kubeStopPortForward($0) },
            portForwards: { try await world.kubePortForwards() },
            portForwardFailure: { _ in nil },
            stopAllPortForwards: {
                for forward in (try? await world.kubePortForwards()) ?? [] { try? await world.kubeStopPortForward(forward.id) }
            },
            exec: { machine, namespace, pod, _, _ in
                guard let found = try await world.kubePods(machine, namespace).first(where: { $0.name == pod }) else { throw DeskError(.invalidInput, "No pod \(namespace)/\(pod)") }
                guard found.phase == "Running" else { throw DeskError(.commandFailed, "pod \(pod) is not running (\(found.phase))", recovery: "Wait for it to run, then try again") }
                return FakeTerminalSession(banner: "sh in \(pod)", prompt: "/ # ")
            },
            top: { machine, namespace, pod in
                guard let found = try await world.kubePods(machine, namespace).first(where: { $0.name == pod }) else { throw DeskError(.invalidInput, "No pod \(namespace)/\(pod)") }
                // The fake cluster runs metrics-server (k3s does); a pod that is not running has no sample.
                guard try await world.kubePods(machine, "kube-system").contains(where: { $0.name.hasPrefix("metrics-server") }) else { return .noMetricsServer }
                guard found.phase == "Running" else { return .notYet }
                return .usage(cpuMillicores: 2 + pod.count % 9, memoryBytes: Int64(8 + pod.count % 40) << 20)
            }
        )
    }
}
