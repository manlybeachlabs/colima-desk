import Foundation

extension FakeWorld {
    /// One container of the shared fake world. Names, images, states, ports, mounts, health and restarts are those of `DeskFakes`
    /// (`World+Containers.swift`), so the app on `--backend fake` and `cdesk` on these fakes show the same world.
    private struct Spec {
        var name: String
        var image: String
        var project: String?
        var service: String?
        var state: String
        var exit = 0
        var ports: [FakePort] = []
        var volume: (name: String, destination: String)?
        var tty = false
        var health: String?
        var restarts = 0
        /// Seconds since the container was created.
        var age: Double = 3_600
        /// Services of the project that must start first (`com.docker.compose.depends_on`).
        var dependsOn: [String] = []
    }

    private static func port(_ host: Int, _ container: Int, ip: String = "0.0.0.0") -> FakePort {
        var p = FakePort(privatePort: container, publicPort: host)
        p.hostIP = ip
        return p
    }

    /// busy-20: Compose `shop` (6), `blog` (4), `metrics` (4) and six loose containers, in the order of `DeskFakes`.
    private static var busySpecs: [Spec] {
        func compose(_ project: String, _ service: String, _ image: String, _ state: String, ports: [FakePort] = [], health: String? = nil, restarts: Int = 0,
                     volume: (String, String)? = nil, age: Double = 86_400, after: [String] = []) -> Spec {
            Spec(name: "\(project)-\(service)-1", image: image, project: project, service: service, state: state, ports: ports,
                 volume: volume.map { (name: $0.0, destination: $0.1) }, health: health, restarts: restarts, age: age, dependsOn: after)
        }
        func loose(_ name: String, _ image: String, _ state: String, ports: [FakePort] = [], tty: Bool = false, age: Double = 3_600) -> Spec {
            Spec(name: name, image: image, state: state, ports: ports, tty: tty, age: age)
        }
        return [
            // Compose creates dependencies first (db, redis, migrate, worker, api, web), so the engine lists web first and db last.
            compose("shop", "web", "nginx:1.27", "running", ports: [port(8080, 80)], age: 86_395, after: ["api"]),
            compose("shop", "api", "node:22-alpine", "running", ports: [port(3000, 3000)], age: 86_396, after: ["db", "redis"]),
            compose("shop", "db", "postgres:16", "running", health: "healthy", volume: ("shop_db-data", "/var/lib/postgresql/data"), age: 86_400),
            compose("shop", "redis", "redis:7", "running", volume: ("shop_redis-data", "/data"), age: 86_399),
            compose("shop", "worker", "python:3.12-slim", "running", restarts: 2, age: 86_397, after: ["redis"]),
            compose("shop", "migrate", "node:22-alpine", "exited", age: 86_398, after: ["db"]),
            compose("blog", "wordpress", "wordpress:6", "running", ports: [port(8081, 80)], volume: ("blog_wp-content", "/var/www/html/wp-content"), age: 172_800),
            compose("blog", "mysql", "mysql:8.4", "running", health: "healthy", volume: ("blog_mysql-data", "/var/lib/mysql"), age: 172_800),
            compose("blog", "proxy", "nginx:1.27", "running", ports: [port(8443, 443)], age: 172_800),
            compose("blog", "backup", "alpine:3.20", "exited", age: 172_800),
            compose("metrics", "prometheus", "prom/prometheus:v3.0.0", "running", ports: [port(9090, 9090)], volume: ("metrics_prom-data", "/prometheus"), age: 604_800),
            compose("metrics", "grafana", "grafana/grafana:11.3.0", "running", ports: [port(3001, 3000)], age: 604_800),
            compose("metrics", "exporter", "python:3.12-slim", "running", health: "unhealthy", restarts: 5, age: 604_800),
            compose("metrics", "proxy", "nginx:1.27", "paused", age: 604_800),
            loose("dev-ubuntu", "ubuntu:24.04", "running", tty: true, age: 7_200),
            loose("cache", "redis:7", "running", ports: [port(6380, 6379, ip: "127.0.0.1")]),
            loose("docs", "nginx:1.27", "running", ports: [port(8090, 80)]),
            loose("hello-alpine", "alpine:3.20", "exited", age: 900),
            loose("scratch-node", "node:22-alpine", "exited", age: 1_800),
            loose("temp-alpine", "alpine:3.20", "created", age: 60),
        ]
    }

    /// k8s-on: Kubernetes' own containers on the Docker runtime (k3s's pods: coredns running, the finished helm installs stopped), the rows
    /// the Containers page folds with the stopped ones (owner's last notes T2). Their images are not in the image list (k3s's own).
    private static var k8sSystemSpecs: [Spec] {
        [
            Spec(name: "k8s_POD_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", image: "rancher/mirrored-pause:3.6", state: "running", age: 5_400),
            Spec(name: "k8s_coredns_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", image: "rancher/mirrored-coredns-coredns:1.12.0", state: "running", age: 5_400),
            Spec(name: "k8s_POD_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", image: "rancher/mirrored-pause:3.6", state: "exited", age: 5_400),
            Spec(name: "k8s_helm_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", image: "rancher/klipper-helm:v0.9.3", state: "exited", age: 5_400),
            Spec(name: "k8s_POD_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_0", image: "rancher/mirrored-pause:3.6", state: "exited", age: 5_400),
            Spec(name: "k8s_helm_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_1", image: "rancher/klipper-helm:v0.9.3", state: "exited", age: 5_400),
        ]
    }

    /// busy-200: 12 Compose projects of 14 services (168) and 32 loose containers, 200 in all; mostly running, some stopped, paused or unhealthy.
    static let busy200Projects = ["shop", "blog", "metrics", "atlas", "billing", "cms", "docs", "edge", "mail", "queue", "search", "auth"]
    private static var busy200Specs: [Spec] {
        let services: [(String, String)] = [("web", "nginx:1.27"), ("api", "node:22-alpine"), ("db", "postgres:16"), ("redis", "redis:7"), ("worker", "python:3.12-slim"),
                                            ("cron", "alpine:3.20"), ("proxy", "nginx:1.27"), ("queue", "redis:7"), ("search", "node:22-alpine"), ("mail", "alpine:3.20"),
                                            ("auth", "node:22-alpine"), ("files", "nginx:1.27"), ("admin", "python:3.12-slim"), ("docs", "nginx:1.27")]
        var out: [Spec] = []
        for (p, project) in busy200Projects.enumerated() {
            for (i, (service, image)) in services.enumerated() {
                let n = p * 14 + i
                let state = n % 17 == 5 ? "exited" : (n % 31 == 7 ? "paused" : "running")
                var spec = Spec(name: "\(project)-\(service)-1", image: image, project: project, service: service, state: state, age: 86_400 + Double(n) * 600)
                if service == "web" { spec.ports = [port(8000 + p, 80)] }
                if service == "db" { spec.health = n % 3 == 0 ? "unhealthy" : "healthy" }
                out.append(spec)
            }
        }
        for i in 1...32 {
            let image = ["alpine:3.20", "ubuntu:24.04", "redis:7", "nginx:1.27"][i % 4]
            var spec = Spec(name: "loose-\(image.split(separator: ":")[0])-\(i)", image: image, state: i % 5 == 0 ? "exited" : "running", age: 600 + Double(i) * 300)
            if i % 4 == 3 { spec.ports = [port(9100 + i, 80)] }
            out.append(spec)
        }
        return out
    }

    /// The engine of `work` in two-running: five containers of its own, none of them Compose.
    private static var workSpecs: [Spec] {
        [Spec(name: "work-web", image: "nginx:1.27", state: "running", ports: [port(8085, 80)], age: 7_200),
         Spec(name: "work-api", image: "node:22-alpine", state: "running", ports: [port(4000, 4000)], age: 7_100),
         Spec(name: "work-db", image: "postgres:16", state: "running", health: "healthy", age: 7_300),
         Spec(name: "work-queue", image: "redis:7", state: "running", age: 7_000),
         Spec(name: "work-job", image: "alpine:3.20", state: "exited", age: 3_000)]
    }

    /// The images of busy-20: eleven tagged ones (sizes of `DeskFakes`) and one dangling one.
    private static let imageSizes: [String: Int64] = [
        "nginx:1.27": 192 << 20, "node:22-alpine": 160 << 20, "postgres:16": 438 << 20, "redis:7": 117 << 20, "python:3.12-slim": 155 << 20,
        "wordpress:6": 702 << 20, "mysql:8.4": 603 << 20, "alpine:3.20": 8 << 20, "prom/prometheus:v3.0.0": 300 << 20,
        "grafana/grafana:11.3.0": 473 << 20, "ubuntu:24.04": 101 << 20,
    ]

    /// Images built for Intel (the row's "amd64" badge, parity I3).
    static let amd64Images: Set<String> = ["mysql:8.4"]

    /// The volumes of busy-20: five of Compose projects and one unused.
    private static let busyVolumes: [(name: String, project: String?, size: Int64, ageDays: Double)] = [
        ("shop_db-data", "shop", 412 << 20, 7), ("shop_redis-data", "shop", 18 << 20, 7), ("blog_wp-content", "blog", 96 << 20, 7),
        ("blog_mysql-data", "blog", 230 << 20, 7), ("metrics_prom-data", "metrics", 1_200 << 20, 7), ("scratch", nil, 4 << 20, 30),
    ]

    /// Fills the world for its scenario. Every scenario is a cut of busy-20, as in `DeskFakes` (`World.seed`):
    /// all-stopped is busy-20 with nothing running, compose-3 its 14 Compose containers, k8s-on its six loose ones (pods come from fake-kubectl).
    func seed() {
        let t = now()
        networks = [
            FakeNetwork(id: FakeUtil.hash("net-bridge"), name: "bridge", driver: "bridge", created: t.addingTimeInterval(-86400 * 60), subnet: "172.17.0.0/16", gateway: "172.17.0.1", predefined: true),
            FakeNetwork(id: FakeUtil.hash("net-host"), name: "host", driver: "host", created: t.addingTimeInterval(-86400 * 60), subnet: "", gateway: "", predefined: true),
            FakeNetwork(id: FakeUtil.hash("net-none"), name: "none", driver: "null", created: t.addingTimeInterval(-86400 * 60), subnet: "", gateway: "", predefined: true),
        ]
        var specs: [Spec]
        var dangling = true
        var projectNetworks: [String]
        switch scenario {
        case .empty, .noColima, .error:
            return
        case .busy20:
            specs = Self.busySpecs
            projectNetworks = ["shop"]
        case .allStopped:
            specs = Self.busySpecs.map { s in
                var s = s
                if s.state == "running" || s.state == "paused" { s.state = "exited" }
                return s
            }
            projectNetworks = ["shop"]
        case .compose3:
            specs = Self.busySpecs.filter { $0.project != nil }
            dangling = false
            projectNetworks = ["blog", "metrics", "shop"]
        case .k8sOn:
            specs = Self.busySpecs.filter { $0.project == nil }
            dangling = false
            specs += Self.k8sSystemSpecs
            projectNetworks = []
        case .busy200:
            specs = Self.busy200Specs
            projectNetworks = Self.busy200Projects
        case .twoRunning:
            specs = Self.workSpecs
            dangling = false
            projectNetworks = []
        case .dockerDesktop:
            seedDockerDesktop()
            return
        }
        // Images: all eleven in busy-20 and all-stopped; only the used ones in compose-3 and k8s-on.
        let used = Set(specs.map(\.image))
        let tags = Self.imageSizes.keys.sorted().filter { dangling || used.contains($0) }
        for (offset, tag) in Self.imageSizes.keys.sorted().enumerated() where tags.contains(tag) {
            let repo = tag.split(separator: ":").dropLast().joined(separator: ":")
            images.append(FakeImage(id: "sha256:" + FakeUtil.hash("image-" + tag), tags: [tag], digests: ["\(repo)@sha256:" + FakeUtil.hash("digest-" + tag)],
                                    created: t.addingTimeInterval(-86400 * 3 * Double(offset + 1)), size: Self.imageSizes[tag] ?? 0,
                                    arch: Self.amd64Images.contains(tag) ? "amd64" : nil))
        }
        if dangling {
            images.append(FakeImage(id: "sha256:" + FakeUtil.hash("image-dangling"), tags: [], digests: [], created: t.addingTimeInterval(-86400 * 40), size: 88 << 20))
        }
        for (offset, project) in projectNetworks.enumerated() { addNetwork("\(project)_default", project: project, subnet: 18 + offset) }
        if scenario == .twoRunning {
            addVolume("work-pgdata", project: nil, size: 64 << 20, ageDays: 3)
        } else if scenario != .k8sOn {
            for v in Self.busyVolumes where scenario != .compose3 || v.project != nil {
                addVolume(v.name, project: v.project, size: v.size, ageDays: v.ageDays)
            }
        }
        for s in specs { addContainer(s) }
    }

    /// Docker Desktop (scenario docker-desktop): Compose `store` (web and db, stopped and running), a loose `scratchpad` with a folder of the Mac,
    /// the volumes `store_db-data` and `uploads` (with files), the images they use and one more.
    private func seedDockerDesktop() {
        let t = now()
        let tags: [(String, Int64, String?)] = [("nginx:1.27", 192 << 20, nil), ("postgres:16", 438 << 20, nil), ("acme/store-api:1.4", 96 << 20, "amd64"), ("alpine:3.20", 8 << 20, nil)]
        for (offset, entry) in tags.enumerated() {
            let repo = entry.0.split(separator: ":").dropLast().joined(separator: ":")
            images.append(FakeImage(id: "sha256:" + FakeUtil.hash("image-" + entry.0), tags: [entry.0], digests: ["\(repo)@sha256:" + FakeUtil.hash("digest-" + entry.0)],
                                    created: t.addingTimeInterval(-86400 * 5 * Double(offset + 1)), size: entry.1, arch: entry.2))
        }
        addNetwork("store_default", project: "store", subnet: 30)
        addVolume("store_db-data", project: "store", size: 54 << 20, ageDays: 12)
        addVolume("uploads", project: nil, size: 3 << 20, ageDays: 20)
        FakeTree.setVolumeFiles("uploads", ["photos/cat.txt": Array("a cat\n".utf8), "notes.txt": Array("Copied from Docker Desktop.\n".utf8)])
        FakeTree.setVolumeFiles("store_db-data", ["PG_VERSION": Array("16\n".utf8)])
        addContainer(Spec(name: "store-web-1", image: "nginx:1.27", project: "store", service: "web", state: "running", ports: [Self.port(8088, 80)], age: 86_000))
        addContainer(Spec(name: "store-db-1", image: "postgres:16", project: "store", service: "db", state: "exited",
                          volume: (name: "store_db-data", destination: "/var/lib/postgresql/data"), age: 86_100))
        addContainer(Spec(name: "scratchpad", image: "alpine:3.20", state: "exited", age: 4_000))
        if let i = containers.firstIndex(where: { $0.name == "scratchpad" }) {
            containers[i].mounts = [FakeMount(type: "bind", name: nil, source: "/Users/Shared/scratch", destination: "/work")]
            containers[i].restartPolicy = "unless-stopped"
        }
    }

    private func addNetwork(_ name: String, project: String?, subnet: Int) {
        var labels: [String: String] = [:]
        if let project {
            labels["com.docker.compose.project"] = project
            labels["com.docker.compose.network"] = "default"
            labels["com.docker.compose.version"] = "2.29.7"
        }
        networks.append(FakeNetwork(id: FakeUtil.hash("net-" + name), name: name, driver: "bridge", created: now().addingTimeInterval(-86400 * 3), subnet: "172.\(subnet).0.0/16", gateway: "172.\(subnet).0.1", labels: labels))
    }

    private func addVolume(_ name: String, project: String?, size: Int64, ageDays: Double = 4) {
        var labels: [String: String] = [:]
        if let project {
            labels["com.docker.compose.project"] = project
            labels["com.docker.compose.volume"] = name.replacingOccurrences(of: project + "_", with: "")
            labels["com.docker.compose.version"] = "2.29.7"
        }
        volumes.append(FakeVolume(name: name, created: now().addingTimeInterval(-86400 * ageDays), labels: labels, size: size))
    }

    private func addContainer(_ s: Spec) {
        let t = now()
        let id = FakeUtil.hash("container-\(machine.profile)-\(s.name)")
        let imageID = images.first { $0.tags.contains(s.image) }?.id ?? "sha256:" + FakeUtil.hash("image-" + s.image)
        var c = FakeContainer(id: id, name: s.name, image: s.image, imageID: imageID, cmd: s.image.hasPrefix("nginx") ? ["nginx", "-g", "daemon off;"] : ["/bin/sh"],
                              created: t.addingTimeInterval(-s.age), state: s.state)
        c.exitCode = s.exit
        c.tty = s.tty
        c.health = s.health
        c.restartCount = s.restarts
        c.cpuSeed = 1 + s.name.count % 5
        // A Compose container sits on its project's network when this scenario has it (busy-20 has shop's only), else on bridge.
        let projectNetwork = s.project.map { "\($0)_default" }
        c.networks = [projectNetwork.flatMap { name in networks.contains { $0.name == name } ? name : nil } ?? "bridge"]
        c.ports = s.ports
        c.ip = "172.17.0.\(2 + containers.count)"
        c.env = ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "APP_NAME=\(s.name)"]
        c.sizeRw = Int64(4_096 * (c.cpuSeed + 1))
        if let v = s.volume {
            c.mounts = [FakeMount(type: "volume", name: v.name, source: "/var/lib/docker/volumes/\(v.name)/_data", destination: v.destination)]
        }
        if let p = s.project, let svc = s.service {
            c.labels = [
                "com.docker.compose.project": p, "com.docker.compose.service": svc,
                "com.docker.compose.container-number": "1", "com.docker.compose.oneoff": "False",
                "com.docker.compose.version": "2.29.7", "com.docker.compose.config-hash": String(FakeUtil.hash("cfg-" + s.name).prefix(64)),
                "com.docker.compose.project.working_dir": "/srv/\(p)",
                "com.docker.compose.depends_on": s.dependsOn.map { "\($0):service_started:false" }.joined(separator: ","),
                "com.docker.compose.project.config_files": "/srv/\(p)/compose.yaml",
            ]
        }
        // As in DeskFakes: running and paused ones are up for two hours, stopped ones exited two hours ago, created ones never ran.
        let twoHours = t.addingTimeInterval(-7_200)
        let start = max(c.created, t.addingTimeInterval(-min(s.age, 7_200 + 1_800)))
        switch s.state {
        case "running", "paused":
            c.startedAt = twoHours < c.created ? c.created : twoHours
        case "created":
            break
        default:
            c.startedAt = start
            c.finishedAt = max(start, twoHours)
        }
        if s.state != "created" {
            let first = c.startedAt ?? start
            let end = c.finishedAt ?? t
            for i in 0..<25 {
                let at = first.addingTimeInterval(max(0, end.timeIntervalSince(first) - 10) * Double(i) / 25)
                c.logs.append(FakeLogLine(date: at, stream: i % 9 == 8 ? 2 : 1, text: Self.logText(c, index: i)))
            }
        }
        containers.append(c)
    }
}
