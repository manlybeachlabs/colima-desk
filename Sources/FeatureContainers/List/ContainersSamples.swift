import DeskKit
import Foundation

/// Sample containers for the snapshot surfaces (the renderer draws in one pass, so the page gets its list up front instead of from the fake world).
/// The set mirrors the fake world's busy-20 scenario: Compose projects shop, blog and metrics plus loose containers.
public enum ContainersSamples {
    static let now = Date(timeIntervalSinceReferenceDate: 820_000_000)

    static func make(_ name: String, _ image: String, _ state: ContainerState, project: String? = nil, ports: [Int: Int] = [:], health: ContainerHealth = .none,
                     restarts: Int = 0, mounts: [ContainerMount] = []) -> Container {
        let service = project.map { name.replacingOccurrences(of: "\($0)-", with: "").replacingOccurrences(of: "-1", with: "") }
        var labels: [String: String] = [:]
        if let project, let service {
            labels = ["com.docker.compose.project": project, "com.docker.compose.service": service, "com.docker.compose.project.working_dir": "~/code/\(project)"]
        }
        let hash = name.unicodeScalars.reduce(5381) { ($0 &* 33 &+ Int($1.value)) & 0xffff_ffff }
        let id = String(repeating: String(format: "%08x", hash), count: 8)
        let status = state == .running ? (health == .none ? "Up 2 hours" : "Up 2 hours (\(health.rawValue))") : state == .paused ? "Up 2 hours (Paused)" : state == .created ? "Created" : "Exited (0) 2 hours ago"
        return Container(id: id, name: name, image: image, state: state, status: status, created: now.addingTimeInterval(-86_400),
                         ports: ports.sorted { $0.key < $1.key }.map { PortBinding(hostPort: $0.key, containerPort: $0.value) }, labels: labels,
                         composeProject: project, composeService: service, health: health, restarts: restarts,
                         networks: [project.map { "\($0)_default" } ?? "bridge"], mounts: mounts)
    }

    /// The busy-20 set.
    public static let busy: [Container] = [
        make("shop-web-1", "nginx:1.27", .running, project: "shop", ports: [8080: 80]),
        make("shop-api-1", "node:22-alpine", .running, project: "shop", ports: [3000: 3000]),
        make("shop-db-1", "postgres:16", .running, project: "shop", health: .healthy,
             mounts: [ContainerMount(type: "volume", source: "shop_db-data", destination: "/var/lib/postgresql/data")]),
        make("shop-redis-1", "redis:7", .running, project: "shop"),
        make("shop-worker-1", "python:3.12-slim", .running, project: "shop", restarts: 2),
        make("shop-migrate-1", "node:22-alpine", .exited, project: "shop"),
        make("blog-wordpress-1", "wordpress:6", .running, project: "blog", ports: [8081: 80]),
        make("blog-mysql-1", "mysql:8.4", .running, project: "blog", health: .healthy),
        make("blog-proxy-1", "nginx:1.27", .running, project: "blog", ports: [8443: 443]),
        make("blog-backup-1", "alpine:3.20", .exited, project: "blog"),
        make("metrics-prometheus-1", "prom/prometheus:v3.0.0", .running, project: "metrics", ports: [9090: 9090]),
        make("metrics-grafana-1", "grafana/grafana:11.3.0", .running, project: "metrics", ports: [3001: 3000]),
        make("metrics-exporter-1", "python:3.12-slim", .running, project: "metrics", health: .unhealthy, restarts: 5),
        make("metrics-proxy-1", "nginx:1.27", .paused, project: "metrics"),
        make("dev-ubuntu", "ubuntu:24.04", .running),
        make("cache", "redis:7", .running, ports: [6380: 6379]),
        make("docs", "nginx:1.27", .running, ports: [8090: 80]),
        make("hello-alpine", "alpine:3.20", .exited),
        make("scratch-node", "node:22-alpine", .exited),
        make("temp-alpine", "alpine:3.20", .created),
    ]

    /// Containers with very long names and images.
    public static let longNames: [Container] = [
        make("a-very-long-compose-project-name-for-testing-web-frontend-1", "registry.example.com/team/really-long-image-name-for-the-frontend:2024.12.05-build-1234",
             .running, project: "a-very-long-compose-project-name-for-testing", ports: [18080: 80]),
        make("a-very-long-compose-project-name-for-testing-background-jobs-worker-1", "registry.example.com/team/worker:latest", .exited,
             project: "a-very-long-compose-project-name-for-testing"),
        make("standalone-container-with-a-name-that-goes-on-and-on-and-on", "ghcr.io/someone/some-tool-with-a-long-name:v1.2.3-alpha.4", .running),
    ]

    /// Sixty loose containers.
    public static let many: [Container] = (1...60).map { n in
        make(String(format: "job-%02d", n), n % 3 == 0 ? "alpine:3.20" : n % 3 == 1 ? "busybox:1.36" : "python:3.12-slim", n % 4 == 0 ? .exited : .running)
    }

    /// The inspect details of a sample container.
    public static func details(_ container: Container) -> ContainerDetails {
        ContainerDetails(container: container, command: ["docker-entrypoint.sh", container.image.hasPrefix("mysql") ? "mysqld" : "postgres"], workingDir: "/", ipAddress: "172.18.0.4",
                         startedAt: now.addingTimeInterval(-7_200), restartPolicy: "unless-stopped")
    }
}
