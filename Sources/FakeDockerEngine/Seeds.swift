import Foundation

extension FakeWorld {
    private struct Spec {
        var name: String
        var image: String
        var project: String?
        var service: String?
        var state: String
        var exit = 0
        var ports: [(Int, Int?)] = []
        var volume: String?
        var tty = false
        var network = "bridge"
        var ageHours = 5.0
    }

    func seed() {
        let t = now()
        networks = [
            FakeNetwork(id: FakeUtil.hash("net-bridge"), name: "bridge", driver: "bridge", created: t.addingTimeInterval(-86400 * 30), subnet: "172.17.0.0/16", gateway: "172.17.0.1", predefined: true),
            FakeNetwork(id: FakeUtil.hash("net-host"), name: "host", driver: "host", created: t.addingTimeInterval(-86400 * 30), subnet: "", gateway: "", predefined: true),
            FakeNetwork(id: FakeUtil.hash("net-none"), name: "none", driver: "null", created: t.addingTimeInterval(-86400 * 30), subnet: "", gateway: "", predefined: true),
        ]
        switch scenario {
        case .empty, .noColima, .error:
            break
        case .compose3:
            seedImages(["nginx:latest", "node:22-alpine", "postgres:16"])
            addNetwork("demo_default", project: "demo", subnet: 18)
            addVolume("demo_pgdata", project: "demo", size: 48_000_000)
            for s in [
                Spec(name: "demo-web-1", image: "nginx:latest", project: "demo", service: "web", state: "running", ports: [(80, 8080)], network: "demo_default"),
                Spec(name: "demo-api-1", image: "node:22-alpine", project: "demo", service: "api", state: "running", ports: [(3000, 3000)], network: "demo_default"),
                Spec(name: "demo-db-1", image: "postgres:16", project: "demo", service: "db", state: "running", ports: [(5432, nil)], volume: "demo_pgdata", network: "demo_default"),
            ] { addContainer(s) }
        case .allStopped:
            seedImages(["nginx:latest", "node:22-alpine", "postgres:16", "alpine:3.20"])
            addVolume("shop_pgdata", project: "shop", size: 30_000_000)
            for s in [
                Spec(name: "shop-web-1", image: "nginx:latest", project: "shop", service: "web", state: "exited", ports: [(80, 8080)], ageHours: 50),
                Spec(name: "shop-api-1", image: "node:22-alpine", project: "shop", service: "api", state: "exited", ports: [(3000, 3000)], ageHours: 50),
                Spec(name: "shop-db-1", image: "postgres:16", project: "shop", service: "db", state: "exited", volume: "shop_pgdata", ageHours: 50),
                Spec(name: "scratch-alpine", image: "alpine:3.20", state: "exited", ageHours: 70),
            ] { addContainer(s) }
        case .k8sOn:
            seedImages(["nginx:latest", "alpine:3.20"])
            for s in [
                Spec(name: "k8s_POD_web-7d9f_default_0", image: "alpine:3.20", state: "running"),
                Spec(name: "k8s_web_web-7d9f_default_0", image: "nginx:latest", state: "running"),
                Spec(name: "k8s_coredns_coredns-5d78_kube-system_0", image: "alpine:3.20", state: "running"),
            ] { addContainer(s) }
        case .busy20:
            seedImages([
                "nginx:latest", "postgres:16", "redis:7-alpine", "node:22-alpine", "python:3.12-slim", "mysql:8",
                "wordpress:6", "grafana/grafana:11.3.0", "prom/prometheus:v2.55.0", "traefik:v3.2", "alpine:3.20", "busybox:1.37",
            ], danglingLast: true)
            addNetwork("shop_default", project: "shop", subnet: 18)
            addVolume("shop_pgdata", project: "shop", size: 310_000_000)
            addVolume("blog_mysql", project: "blog", size: 180_000_000)
            addVolume("metrics_grafana", project: "metrics", size: 12_000_000)
            addVolume("devdata", project: nil, size: 64_000_000)
            addVolume("scratch_cache", project: nil, size: 2_000_000)
            addVolume(FakeUtil.hash("anonymous-volume-1"), project: nil, size: 4_096)
            let specs: [Spec] = [
                Spec(name: "shop-web-1", image: "nginx:latest", project: "shop", service: "web", state: "running", ports: [(80, 8080)], network: "shop_default"),
                Spec(name: "shop-api-1", image: "node:22-alpine", project: "shop", service: "api", state: "running", ports: [(3000, 3000)], network: "shop_default"),
                Spec(name: "shop-db-1", image: "postgres:16", project: "shop", service: "db", state: "running", ports: [(5432, nil)], volume: "shop_pgdata", network: "shop_default"),
                Spec(name: "shop-cache-1", image: "redis:7-alpine", project: "shop", service: "cache", state: "running", ports: [(6379, nil)], network: "shop_default"),
                Spec(name: "shop-worker-1", image: "node:22-alpine", project: "shop", service: "worker", state: "exited", exit: 0, network: "shop_default", ageHours: 30),
                Spec(name: "blog-wordpress-1", image: "wordpress:6", project: "blog", service: "wordpress", state: "running", ports: [(80, 8081)]),
                Spec(name: "blog-db-1", image: "mysql:8", project: "blog", service: "db", state: "running", ports: [(3306, nil)], volume: "blog_mysql"),
                Spec(name: "blog-redis-1", image: "redis:7-alpine", project: "blog", service: "redis", state: "exited", exit: 137, ageHours: 40),
                Spec(name: "metrics-grafana-1", image: "grafana/grafana:11.3.0", project: "metrics", service: "grafana", state: "running", ports: [(3000, 3001)], volume: "metrics_grafana"),
                Spec(name: "metrics-prometheus-1", image: "prom/prometheus:v2.55.0", project: "metrics", service: "prometheus", state: "running", ports: [(9090, 9090)]),
                Spec(name: "metrics-traefik-1", image: "traefik:v3.2", project: "metrics", service: "traefik", state: "running", ports: [(80, 8088)]),
                Spec(name: "metrics-exporter-1", image: "alpine:3.20", project: "metrics", service: "exporter", state: "exited", exit: 1, ageHours: 12),
                Spec(name: "dev-postgres", image: "postgres:16", state: "running", ports: [(5432, 5432)], volume: "devdata"),
                Spec(name: "debug-shell", image: "alpine:3.20", state: "running", tty: true),
                Spec(name: "web-proxy", image: "traefik:v3.2", state: "running", ports: [(80, 80), (443, 443)]),
                Spec(name: "py-notebook", image: "python:3.12-slim", state: "running", ports: [(8888, 8888)]),
                Spec(name: "old-redis", image: "redis:7-alpine", state: "exited", exit: 0, ageHours: 200),
                Spec(name: "scratch-alpine", image: "alpine:3.20", state: "exited", exit: 0, volume: "scratch_cache", ageHours: 100),
                Spec(name: "busy-box", image: "busybox:1.37", state: "exited", exit: 0, ageHours: 150),
                Spec(name: "tmp-node", image: "node:22-alpine", state: "exited", exit: 1, ageHours: 20),
            ]
            for s in specs { addContainer(s) }
        }
    }

    private func seedImages(_ tags: [String], danglingLast: Bool = false) {
        let t = now()
        for (i, tag) in tags.enumerated() {
            let repo = tag.split(separator: ":").dropLast().joined(separator: ":")
            images.append(FakeImage(
                id: "sha256:" + FakeUtil.hash("image-" + tag), tags: [tag],
                digests: ["\(repo)@sha256:" + FakeUtil.hash("digest-" + tag)],
                created: t.addingTimeInterval(-86400 * Double(10 + i * 9)),
                size: Int64(8_000_000 + (i * 37) % 11 * 21_000_000)))
        }
        if danglingLast, !images.isEmpty {
            images[images.count - 1].tags = []
            images[images.count - 1].digests = []
            images[images.count - 1].size = 95_000_000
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

    private func addVolume(_ name: String, project: String?, size: Int64) {
        var labels: [String: String] = [:]
        if let project {
            labels["com.docker.compose.project"] = project
            labels["com.docker.compose.volume"] = name.replacingOccurrences(of: project + "_", with: "")
            labels["com.docker.compose.version"] = "2.29.7"
        }
        volumes.append(FakeVolume(name: name, created: now().addingTimeInterval(-86400 * 4), labels: labels, size: size))
    }

    private func addContainer(_ s: Spec) {
        let t = now()
        let id = FakeUtil.hash("container-\(machine.profile)-\(s.name)")
        let imageID = images.first { $0.tags.contains(s.image) }?.id ?? "sha256:" + FakeUtil.hash("image-" + s.image)
        var c = FakeContainer(id: id, name: s.name, image: s.image, imageID: imageID, cmd: s.image.hasPrefix("nginx") ? ["nginx", "-g", "daemon off;"] : ["/bin/sh"], created: t.addingTimeInterval(-3600 * (s.ageHours + 0.5)), state: s.state)
        c.exitCode = s.exit
        c.tty = s.tty
        c.cpuSeed = 1 + s.name.count % 5
        c.networks = [s.network]
        c.ports = s.ports.map { FakePort(privatePort: $0.0, publicPort: $0.1) }
        c.ip = "172.17.0.\(2 + containers.count)"
        c.env = ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "APP_NAME=\(s.name)"]
        c.sizeRw = Int64(4_096 * (c.cpuSeed + 1))
        if let v = s.volume {
            c.mounts = [FakeMount(type: "volume", name: v, source: "/var/lib/docker/volumes/\(v)/_data", destination: "/data")]
        }
        if let p = s.project, let svc = s.service {
            c.labels = [
                "com.docker.compose.project": p, "com.docker.compose.service": svc,
                "com.docker.compose.container-number": "1", "com.docker.compose.oneoff": "False",
                "com.docker.compose.version": "2.29.7", "com.docker.compose.config-hash": String(FakeUtil.hash("cfg-" + s.name).prefix(64)),
                "com.docker.compose.project.working_dir": "/srv/\(p)",
                "com.docker.compose.project.config_files": "/srv/\(p)/compose.yaml",
            ]
        }
        let start = t.addingTimeInterval(-3600 * s.ageHours)
        if s.state == "running" {
            c.startedAt = start
        } else {
            c.startedAt = start
            c.finishedAt = start.addingTimeInterval(1800)
        }
        let end = c.finishedAt ?? t
        for i in 0..<25 {
            let at = start.addingTimeInterval((end.timeIntervalSince(start) - 10) * Double(i) / 25)
            c.logs.append(FakeLogLine(date: at, stream: i % 9 == 8 ? 2 : 1, text: Self.logText(c, index: i)))
        }
        containers.append(c)
    }
}
