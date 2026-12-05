import Foundation

/// The engine's objects on disk, so a machine's containers, images, volumes and networks survive a stop and start of the machine
/// (and a delete without `--data`), as in DeskFakes' world.
struct FakeWorldState: Codable {
    var containers: [FakeContainer]
    var images: [FakeImage]
    var volumes: [FakeVolume]
    var networks: [FakeNetwork]
}

extension FakeWorld {
    /// Writes the objects with every container stopped (running and paused ones exit with 0, as when the machine stops).
    public func save(to path: String) {
        let state: FakeWorldState = locked {
            var stopped = containers
            let t = now()
            for i in stopped.indices where stopped[i].state == "running" || stopped[i].state == "paused" {
                stopped[i].state = "exited"
                stopped[i].exitCode = 0
                stopped[i].finishedAt = t
            }
            return FakeWorldState(containers: stopped, images: images, volumes: volumes, networks: networks)
        }
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        guard let data = try? encoder.encode(state) else { return }
        let tmp = path + ".tmp"
        FileManager.default.createFile(atPath: tmp, contents: data)
        rename(tmp, path)
    }

    /// Replaces the seeded objects with the saved ones when the file exists.
    @discardableResult
    public func restore(from path: String) -> Bool {
        guard let data = FileManager.default.contents(atPath: path) else { return false }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        guard let state = try? decoder.decode(FakeWorldState.self, from: data) else { return false }
        locked {
            containers = state.containers
            images = state.images
            volumes = state.volumes
            networks = state.networks
        }
        return true
    }
}
