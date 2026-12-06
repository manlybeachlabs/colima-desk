import DeskKit
import Foundation

// Fixtures for the machine-UX review (A6): `busy-200` (one machine, 200 containers) and `two-running` (two machines up at once, each with
// containers of its own). The fake Docker engine (`FakeDockerEngine/Seeds.swift`) seeds the same names and counts.
extension World {
    static let busy200Projects = ["shop", "blog", "metrics", "atlas", "billing", "cms", "docs", "edge", "mail", "queue", "search", "auth"]

    /// 12 Compose projects of 14 services (168) and 32 loose containers: 200.
    static func busy200Containers() -> [Container] {
        let services: [(String, String)] = [("web", "nginx:1.27"), ("api", "node:22-alpine"), ("db", "postgres:16"), ("redis", "redis:7"), ("worker", "python:3.12-slim"),
                                            ("cron", "alpine:3.20"), ("proxy", "nginx:1.27"), ("queue", "redis:7"), ("search", "node:22-alpine"), ("mail", "alpine:3.20"),
                                            ("auth", "node:22-alpine"), ("files", "nginx:1.27"), ("admin", "python:3.12-slim"), ("docs", "nginx:1.27")]
        var out: [Container] = []
        for (p, project) in busy200Projects.enumerated() {
            for (i, (service, image)) in services.enumerated() {
                let n = p * 14 + i
                let state: ContainerState = n % 17 == 5 ? .exited : (n % 31 == 7 ? .paused : .running)
                let health: ContainerHealth = service == "db" ? (n % 3 == 0 ? .unhealthy : .healthy) : .none
                let name = "\(project)-\(service)-1"
                out.append(Container(id: Fake.id(name), name: name, image: image, state: state, status: statusText(state, health: health), created: Fake.ago(86_400 + Double(n) * 600),
                                     ports: service == "web" ? [PortBinding(hostPort: 8000 + p, containerPort: 80)] : [],
                                     labels: ["com.docker.compose.project": project, "com.docker.compose.service": service],
                                     composeProject: project, composeService: service, health: health, networks: ["\(project)_default"]))
            }
        }
        for i in 1...32 {
            let image = ["alpine:3.20", "ubuntu:24.04", "redis:7", "nginx:1.27"][i % 4]
            let state: ContainerState = i % 5 == 0 ? .exited : .running
            let name = "loose-\(image.split(separator: ":")[0])-\(i)"
            out.append(Container(id: Fake.id(name), name: name, image: image, state: state, status: statusText(state, health: .none), created: Fake.ago(600 + Double(i) * 300),
                                 ports: i % 4 == 3 ? [PortBinding(hostPort: 9100 + i, containerPort: 80)] : [], networks: ["bridge"]))
        }
        return out
    }

    static func busy200Machines() -> [FakeMachine] {
        var main = FakeMachine(
            machine: Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: socketPath("default"), address: "192.168.106.2"),
            config: MachineConfig(name: "default", cpus: 4, memoryGiB: 8, diskGiB: 100, networkAddress: true)
        )
        main.containers = busy200Containers()
        main.images = busyImages(main.containers)
        main.volumes = busyVolumes()
        main.networks = busyNetworks(main.containers.filter { $0.composeProject != nil })
        if let bridge = main.networks.firstIndex(where: { $0.name == "bridge" }) {
            main.networks[bridge].containers = main.containers.filter { $0.composeProject == nil }.map(\.name)
        }
        return [main]
    }

    /// `default` as in busy-20, and `work` running too with five containers of its own (none of them Compose).
    static func twoRunningMachines() -> [FakeMachine] {
        var machines = busyMachines()
        var work = machines[1]
        work.machine.status = .running
        work.machine.dockerSocket = socketPath("work")
        work.machine.address = "192.168.106.3"
        func loose(_ name: String, _ image: String, _ state: ContainerState, ports: [PortBinding] = [], health: ContainerHealth = .none, age: Double) -> Container {
            Container(id: Fake.id("work-" + name), name: name, image: image, state: state, status: statusText(state, health: health), created: Fake.ago(age), ports: ports, health: health, networks: ["bridge"])
        }
        work.containers = [
            loose("work-web", "nginx:1.27", .running, ports: [PortBinding(hostPort: 8085, containerPort: 80)], age: 7_200),
            loose("work-api", "node:22-alpine", .running, ports: [PortBinding(hostPort: 4000, containerPort: 4000)], age: 7_100),
            loose("work-db", "postgres:16", .running, health: .healthy, age: 7_300),
            loose("work-queue", "redis:7", .running, age: 7_000),
            loose("work-job", "alpine:3.20", .exited, age: 3_000),
        ]
        work.images = busyImages(work.containers).filter { $0.containers > 0 }
        work.volumes = [Volume(name: "work-pgdata", created: Fake.ago(86_400 * 3), sizeBytes: 64 << 20, usedBy: ["work-db"])]
        work.networks = busyNetworks(work.containers)
        machines[1] = work
        return machines
    }
}
