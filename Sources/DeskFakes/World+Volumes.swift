import DeskKit
import Foundation

// Volumes: six in busy-20 (five of Compose projects, one unused).
extension World {
    static func busyVolumes() -> [Volume] {
        func compose(_ project: String, _ name: String, _ size: Int64, usedBy: String) -> Volume {
            Volume(name: "\(project)_\(name)", created: Fake.ago(86_400 * 7), sizeBytes: size, usedBy: [usedBy], labels: ["com.docker.compose.project": project, "com.docker.compose.volume": name])
        }
        return [
            compose("shop", "db-data", 412 << 20, usedBy: "shop-db-1"),
            compose("shop", "redis-data", 18 << 20, usedBy: "shop-redis-1"),
            compose("blog", "wp-content", 96 << 20, usedBy: "blog-wordpress-1"),
            compose("blog", "mysql-data", 230 << 20, usedBy: "blog-mysql-1"),
            compose("metrics", "prom-data", 1_200 << 20, usedBy: "metrics-prometheus-1"),
            Volume(name: "scratch", created: Fake.ago(86_400 * 30), sizeBytes: 4 << 20),
        ]
    }

    func listVolumes(_ machine: String) throws -> [Volume] {
        machines[try running(machine)].volumes
    }

    func createVolume(_ machine: String, _ name: String) throws -> Volume {
        let m = try running(machine)
        // An empty name: Docker picks one (a 64-hex id), as the engine does for `docker volume create` without a name.
        let name = name.isEmpty ? String(format: "%064x", machines[m].volumes.count + 1) : name
        if let existing = machines[m].volumes.first(where: { $0.name == name }) { return existing }
        let volume = Volume(name: name, created: Fake.epoch, sizeBytes: 0)
        machines[m].volumes.append(volume)
        return volume
    }

    func removeVolume(_ machine: String, _ name: String, force: Bool) throws {
        let m = try running(machine)
        guard let i = machines[m].volumes.firstIndex(where: { $0.name == name }) else { throw DeskError(.volumeNotFound, "No volume \(name)") }
        if !machines[m].volumes[i].usedBy.isEmpty && !force {
            throw DeskError(.inUse, "Volume \(name) is in use by \(machines[m].volumes[i].usedBy.joined(separator: ", "))", recovery: "Remove the containers first")
        }
        machines[m].volumes.remove(at: i)
    }

    func pruneVolumes(_ machine: String) throws -> PruneResult {
        let m = try running(machine)
        let gone = machines[m].volumes.filter { $0.usedBy.isEmpty }
        machines[m].volumes.removeAll { $0.usedBy.isEmpty }
        return PruneResult(deleted: gone.map(\.name), reclaimedBytes: gone.reduce(0) { $0 + ($1.sizeBytes ?? 0) })
    }
}

extension VolumesClient {
    public static func fake(_ world: World) -> Self {
        VolumesClient(
            list: { try await world.listVolumes($0) },
            create: { try await world.createVolume($0, $1) },
            remove: { try await world.removeVolume($0, $1, force: $2) },
            prune: { try await world.pruneVolumes($0) }
        )
    }
}
