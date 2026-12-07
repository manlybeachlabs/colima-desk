import DeskKit
import Foundation

// Containers: the busy-20 set, actions, logs, events, exec sessions, files.
extension World {
    static func busyContainers() -> [Container] {
        func compose(_ project: String, _ service: String, _ image: String, _ state: ContainerState, ports: [PortBinding] = [], health: ContainerHealth = .none,
                     restarts: Int = 0, mounts: [ContainerMount] = [], age: Double = 86_400) -> Container {
            let name = "\(project)-\(service)-1"
            return Container(id: Fake.id(name), name: name, image: image, state: state, status: statusText(state, health: health), created: Fake.ago(age), ports: ports,
                             labels: ["com.docker.compose.project": project, "com.docker.compose.service": service,
                                      "com.docker.compose.project.working_dir": "/Users/<name>/code/\(project)"],
                             composeProject: project, composeService: service, health: health, restarts: restarts, networks: ["\(project)_default"], mounts: mounts)
        }
        func loose(_ name: String, _ image: String, _ state: ContainerState, ports: [PortBinding] = [], age: Double = 3_600) -> Container {
            Container(id: Fake.id(name), name: name, image: image, state: state, status: statusText(state, health: .none), created: Fake.ago(age), ports: ports, networks: ["bridge"])
        }
        return [
            compose("shop", "web", "nginx:1.27", .running, ports: [PortBinding(hostPort: 8080, containerPort: 80)]),
            compose("shop", "api", "node:22-alpine", .running, ports: [PortBinding(hostPort: 3000, containerPort: 3000)]),
            compose("shop", "db", "postgres:16", .running, health: .healthy, mounts: [ContainerMount(type: "volume", source: "shop_db-data", destination: "/var/lib/postgresql/data")]),
            compose("shop", "redis", "redis:7", .running, mounts: [ContainerMount(type: "volume", source: "shop_redis-data", destination: "/data")]),
            compose("shop", "worker", "python:3.12-slim", .running, restarts: 2),
            compose("shop", "migrate", "node:22-alpine", .exited),
            compose("blog", "wordpress", "wordpress:6", .running, ports: [PortBinding(hostPort: 8081, containerPort: 80)],
                    mounts: [ContainerMount(type: "volume", source: "blog_wp-content", destination: "/var/www/html/wp-content")], age: 172_800),
            compose("blog", "mysql", "mysql:8.4", .running, health: .healthy, mounts: [ContainerMount(type: "volume", source: "blog_mysql-data", destination: "/var/lib/mysql")], age: 172_800),
            compose("blog", "proxy", "nginx:1.27", .running, ports: [PortBinding(hostPort: 8443, containerPort: 443)], age: 172_800),
            compose("blog", "backup", "alpine:3.20", .exited, age: 172_800),
            compose("metrics", "prometheus", "prom/prometheus:v3.0.0", .running, ports: [PortBinding(hostPort: 9090, containerPort: 9090)],
                    mounts: [ContainerMount(type: "volume", source: "metrics_prom-data", destination: "/prometheus")], age: 604_800),
            compose("metrics", "grafana", "grafana/grafana:11.3.0", .running, ports: [PortBinding(hostPort: 3001, containerPort: 3000)], age: 604_800),
            compose("metrics", "exporter", "python:3.12-slim", .running, health: .unhealthy, restarts: 5, age: 604_800),
            compose("metrics", "proxy", "nginx:1.27", .paused, age: 604_800),
            loose("dev-ubuntu", "ubuntu:24.04", .running, age: 7_200),
            loose("cache", "redis:7", .running, ports: [PortBinding(hostIP: "127.0.0.1", hostPort: 6380, containerPort: 6379)]),
            loose("docs", "nginx:1.27", .running, ports: [PortBinding(hostPort: 8090, containerPort: 80)]),
            loose("hello-alpine", "alpine:3.20", .exited, age: 900),
            loose("scratch-node", "node:22-alpine", .exited, age: 1_800),
            loose("temp-alpine", "alpine:3.20", .created, age: 60),
        ]
    }

    /// k8s-on: Kubernetes' own containers on the Docker runtime (k3s's pods: coredns running, the finished helm installs stopped), as the
    /// fake engine's (`FakeWorld.k8sSystemSpecs`): the Containers page folds them with the stopped ones (owner's last notes T2).
    static func k8sSystemContainers() -> [Container] {
        func k8s(_ name: String, _ image: String, _ state: ContainerState) -> Container {
            let pod = name.split(separator: "_").dropFirst(2).first.map(String.init) ?? name
            return Container(id: Fake.id(name), name: name, image: image, state: state, status: statusText(state, health: .none), created: Fake.ago(5_400),
                             labels: ["io.kubernetes.pod.name": pod, "io.kubernetes.pod.namespace": "kube-system"], networks: ["none"])
        }
        return [
            k8s("k8s_POD_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", "rancher/mirrored-pause:3.6", .running),
            k8s("k8s_coredns_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", "rancher/mirrored-coredns-coredns:1.12.0", .running),
            k8s("k8s_POD_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", "rancher/mirrored-pause:3.6", .exited),
            k8s("k8s_helm_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", "rancher/klipper-helm:v0.9.3", .exited),
            k8s("k8s_POD_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_0", "rancher/mirrored-pause:3.6", .exited),
            k8s("k8s_helm_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_1", "rancher/klipper-helm:v0.9.3", .exited),
        ]
    }

    static func statusText(_ state: ContainerState, health: ContainerHealth) -> String {
        switch state {
        case .running: return health == .none ? "Up 2 hours" : "Up 2 hours (\(health.rawValue))"
        case .paused: return "Up 2 hours (Paused)"
        case .exited: return "Exited (0) 2 hours ago"
        case .created: return "Created"
        case .restarting: return "Restarting (1) 5 seconds ago"
        case .removing: return "Removal In Progress"
        case .dead: return "Dead"
        }
    }

    func containerIndex(_ machine: String, _ id: String) throws -> (Int, Int) {
        let m = try running(machine)
        guard let c = machines[m].containers.firstIndex(where: { $0.id == id || $0.name == id || $0.id.hasPrefix(id) && id.count >= 12 }) else {
            throw DeskError(.containerNotFound, "No container \(id) on \(machine)")
        }
        return (m, c)
    }

    func listContainers(_ machine: String) throws -> [Container] {
        machines[try running(machine)].containers
    }

    func inspectContainer(_ machine: String, _ id: String) throws -> ContainerDetails {
        let (m, c) = try containerIndex(machine, id)
        let container = machines[m].containers[c]
        return ContainerDetails(container: container, command: Fake.command(image: container.image), entrypoint: [], env: ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"],
                                workingDir: "/", ipAddress: container.state.isRunning ? "172.17.0.\(c + 2)" : nil,
                                startedAt: container.state.isRunning ? Fake.ago(7_200) : nil, finishedAt: container.state == .exited ? Fake.ago(7_200) : nil,
                                exitCode: container.state == .exited ? 0 : nil, restartPolicy: container.composeProject == nil ? "no" : "unless-stopped")
    }

    func act(_ machine: String, _ id: String, _ action: ContainerAction) async throws {
        let (m, c) = try containerIndex(machine, id)
        let target: ContainerState
        switch action {
        case .start, .restart, .unpause: target = .running
        case .stop, .kill: target = .exited
        case .pause: target = .paused
        }
        await pause()
        guard machines.indices.contains(m), machines[m].containers.indices.contains(c) else { return }
        machines[m].containers[c].state = target
        machines[m].containers[c].status = target == .running ? "Up Less than a second" : World.statusText(target, health: .none)
        if action == .kill { machines[m].containers[c].status = "Exited (137) Less than a second ago" }
    }

    func removeContainer(_ machine: String, _ id: String, force: Bool) throws {
        let (m, c) = try containerIndex(machine, id)
        if machines[m].containers[c].state.isRunning && !force {
            throw DeskError(.inUse, "Container \(machines[m].containers[c].name) is running", recovery: "Stop it first or remove it with force")
        }
        machines[m].containers.remove(at: c)
    }

    func logLines(_ machine: String, _ id: String) throws -> (String, Bool) {
        let (m, c) = try containerIndex(machine, id)
        let container = machines[m].containers[c]
        return (container.name, container.state.isRunning)
    }

    static func logLine(_ name: String, _ n: Int) -> LogLine {
        let messages = ["GET / 200 0.8ms", "GET /health 200 0.2ms", "worker heartbeat", "POST /api/orders 201 12ms", "cache miss for key session:\(n)", "WARN slow query 210ms"]
        let text = "\(name) | \(messages[n % messages.count])"
        return LogLine(stream: n % 9 == 8 ? .stderr : .stdout, time: Fake.ago(Double(500 - n)), text: text)
    }
}

extension ContainersClient {
    public static func fake(_ world: World) -> Self {
        ContainersClient(
            list: { try await world.listContainers($0) },
            inspect: { try await world.inspectContainer($0, $1) },
            start: { try await world.act($0, $1, .start) },
            stop: { try await world.act($0, $1, .stop) },
            restart: { try await world.act($0, $1, .restart) },
            kill: { try await world.act($0, $1, .kill) },
            killSignal: { m, id, _ in try await world.act(m, id, .kill) },
            pause: { try await world.act($0, $1, .pause) },
            unpause: { try await world.act($0, $1, .unpause) },
            projectAction: { machine, project, action in
                let members = try await world.listContainers(machine).filter { $0.composeProject == project }
                return try await ComposeProjectPlan.run(action, project: project, members: members) { try await world.act(machine, $1, $0) }
            },
            removeProject: { machine, project, force in
                let members = try await world.listContainers(machine).filter { $0.composeProject == project }
                return try await ComposeProjectPlan.remove(project: project, members: members, force: force) { try await world.removeContainer(machine, $0, force: $1) }
            },
            remove: { try await world.removeContainer($0, $1, force: $2) },
            logs: { machine, id, options in
                world.stream { continuation in
                    let (name, running) = try await world.logLines(machine, id)
                    let total = 120
                    let first = max(0, total - (options.tail ?? total))
                    for n in first..<total { continuation.yield(World.logLine(name, n)) }
                    guard options.follow, running else { return }
                    var n = total
                    while !Task.isCancelled {
                        try await Task.sleep(for: world.tick)
                        continuation.yield(World.logLine(name, n))
                        n += 1
                    }
                }
            },
            events: { machine in
                world.stream { _ in
                    _ = try await world.listContainers(machine)
                    while !Task.isCancelled { try await Task.sleep(for: .seconds(3600)) }
                }
            }
        )
    }
}

/// A fake terminal: prints a banner and a prompt, echoes what is typed, runs `exit`.
final class FakeTerminalSession: TerminalSession, @unchecked Sendable {
    let output: AsyncThrowingStream<[UInt8], any Error>
    private let continuation: AsyncThrowingStream<[UInt8], any Error>.Continuation
    private let lock = NSLock()
    private var code: Int32?
    private let prompt: String

    init(banner: String, prompt: String) {
        (output, continuation) = AsyncThrowingStream<[UInt8], any Error>.makeStream()
        self.prompt = prompt
        continuation.yield(Array("\(banner)\r\n\(prompt)".utf8))
    }

    func write(_ bytes: [UInt8]) async throws {
        if lock.withLock({ code }) != nil { throw DeskError(.commandFailed, "The terminal has ended") }
        var echo: [UInt8] = []
        for byte in bytes {
            if byte == 13 || byte == 10 { echo += Array("\r\n\(prompt)".utf8) } else { echo.append(byte) }
        }
        continuation.yield(echo)
        if String(decoding: bytes, as: UTF8.self).contains("exit") {
            lock.withLock { code = 0 }
            continuation.finish()
        }
    }

    func resize(_ size: TerminalSize) async throws {}

    func exitCode() async -> Int32? { lock.withLock { code } }

    func close() async {
        lock.withLock { if code == nil { code = 0 } }
        continuation.finish()
    }
}

extension ExecClient {
    public static func fake(_ world: World) -> Self {
        ExecClient(
            container: { machine, id, command, _ in
                let (name, running) = try await world.logLines(machine, id)
                guard running else { throw DeskError(.invalidInput, "Container \(name) is not running", recovery: "Start it first") }
                return FakeTerminalSession(banner: "\(command.joined(separator: " ")) in \(name)", prompt: "/ # ")
            },
            machine: { name, _ in
                _ = try await world.machineUsage(name)
                return FakeTerminalSession(banner: "Welcome to Ubuntu 24.04.3 LTS (colima \(name))", prompt: "colima:~$ ")
            }
        )
    }
}

extension ArchiveClient {
    /// A small fixed tree: /etc/hostname, /etc/os-release, /app/index.html, /var/log.
    static let tree: [String: [FileEntry]] = [
        "/": [FileEntry(path: "/app", name: "app", kind: .directory, modified: Fake.ago(86_400), mode: "drwxr-xr-x"), FileEntry(path: "/bin", name: "bin", kind: .symlink, modified: Fake.ago(1_209_600), mode: "lrwxrwxrwx", linkTarget: "usr/bin"),
              FileEntry(path: "/etc", name: "etc", kind: .directory, modified: Fake.ago(7_200), mode: "drwxr-xr-x"), FileEntry(path: "/var", name: "var", kind: .directory, modified: Fake.ago(604_800), mode: "drwxr-xr-x")],
        "/app": [FileEntry(path: "/app/index.html", name: "index.html", kind: .file, size: 612, modified: Fake.ago(86_400), mode: "-rw-r--r--"),
                 FileEntry(path: "/app/config.json", name: "config.json", kind: .file, size: 148, modified: Fake.ago(86_400), mode: "-rw-r--r--")],
        "/etc": [FileEntry(path: "/etc/hostname", name: "hostname", kind: .file, size: 13, modified: Fake.ago(7_200), mode: "-rw-r--r--"),
                 FileEntry(path: "/etc/os-release", name: "os-release", kind: .file, size: 94, modified: Fake.ago(604_800), mode: "-rw-r--r--")],
        "/var": [FileEntry(path: "/var/log", name: "log", kind: .directory, modified: Fake.ago(3_600), mode: "drwxr-xr-x")],
        "/var/log": [],
    ]
    static let files: [String: String] = [
        "/app/index.html": "<!DOCTYPE html>\n<html><body><h1>Welcome</h1></body></html>\n",
        "/app/config.json": "{\n  \"port\": 80,\n  \"debug\": false\n}\n",
        "/etc/hostname": "fake-container\n",
        "/etc/os-release": "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\n",
    ]

    /// A volume's helper container (`VolumesClient.openHelper`, "helper-<volume>"): the volume under /volume, as fake-dockerd serves it.
    static let volumeTree: [String: [FileEntry]] = [
        "/": [FileEntry(path: "/volume", name: "volume", kind: .directory, mode: "drwxr-xr-x")],
        "/volume": [FileEntry(path: "/volume/data", name: "data", kind: .directory, modified: Fake.ago(3_600), mode: "drwxr-xr-x"),
                    FileEntry(path: "/volume/README.txt", name: "README.txt", kind: .file, size: 42, modified: Fake.ago(3_600), mode: "-rw-r--r--")],
        "/volume/data": [FileEntry(path: "/volume/data/db.sqlite", name: "db.sqlite", kind: .file, size: 24_576, modified: Fake.ago(7_200), mode: "-rw-r--r--")],
    ]
    static let volumeFiles: [String: String] = ["/volume/README.txt": "Files of this volume, as a container sees them.\n"]

    public static func fake(_ world: World) -> Self {
        /// A container of the list, or a temporary one the app made (an image's "scratch-…", a volume's "helper-…": never listed, served
        /// while their machine runs), so the Files tab of an image and of a volume works on the in-memory world as over fake-dockerd.
        @Sendable func check(_ machine: String, _ id: String) async throws {
            if id.hasPrefix("scratch-") || id.hasPrefix("helper-") { _ = try await world.listImages(machine) } else { _ = try await world.inspectContainer(machine, id) }
        }
        @Sendable func entries(_ machine: String, _ id: String, _ path: String) async throws -> [FileEntry] {
            try await check(machine, id)
            let key = path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path
            guard let entries = (id.hasPrefix("helper-") ? volumeTree : tree)[key] else { throw DeskError(.invalidInput, "No folder \(path) in the container") }
            return entries
        }
        return ArchiveClient(
            list: { try await entries($0, $1, $2) },
            listing: { FileListing(entries: try await entries($0, $1, $2)) },
            read: { machine, id, path, maxBytes in
                try await check(machine, id)
                guard let text = (id.hasPrefix("helper-") ? volumeFiles : files)[path] else { throw DeskError(.invalidInput, "No file \(path) in the container") }
                return Data(text.utf8.prefix(maxBytes))
            }
        )
    }
}

extension StatsClient {
    static func sample(_ container: Container, tick: Int) -> ContainerStats {
        let seed = Double(container.name.utf8.reduce(0) { $0 + Int($1) } % 40)
        let wave = sin(Double(tick) / 3) * 4
        return ContainerStats(containerID: container.id, time: Fake.epoch.addingTimeInterval(Double(tick)), cpuPercent: max(0.1, seed / 4 + wave),
                              memoryBytes: Int64(40 + seed * 6) << 20, memoryLimitBytes: 8 << 30, networkRxBytes: Int64(tick * 2_048) + 1_000_000,
                              networkTxBytes: Int64(tick * 1_024) + 400_000, blockReadBytes: Int64(seed + 1) * 60_000 + Int64(Fake.cumulative(Double(tick), base: 40_000, depth: 0.7, period: 5)),
                              blockWriteBytes: Int64(seed + 1) * 20_000 + Int64(Fake.cumulative(Double(tick), base: 160_000, depth: 0.5, period: 7)), pids: 4 + Int(seed) % 8)
    }

    public static func fake(_ world: World) -> Self {
        StatsClient(
            container: { machine, id in
                world.stream { continuation in
                    let container = try await world.inspectContainer(machine, id).container
                    guard container.state.isRunning else { return }
                    var tick = 0
                    while !Task.isCancelled {
                        continuation.yield(sample(container, tick: tick))
                        tick += 1
                        try await Task.sleep(for: world.tick)
                    }
                }
            },
            all: { machine in
                world.stream { continuation in
                    var tick = 0
                    while !Task.isCancelled {
                        let running = try await world.listContainers(machine).filter { $0.state.isRunning }
                        continuation.yield(running.map { sample($0, tick: tick) })
                        tick += 1
                        try await Task.sleep(for: world.tick)
                    }
                }
            },
            machine: { name in
                world.stream { continuation in
                    while !Task.isCancelled {
                        continuation.yield(try await world.machineUsage(name))
                        try await Task.sleep(for: world.tick)
                    }
                }
            }
        )
    }
}
