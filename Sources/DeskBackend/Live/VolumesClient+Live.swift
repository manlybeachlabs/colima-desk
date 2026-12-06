import DeskKit
import Foundation

extension VolumesClient {
    /// The live VolumesClient on the machine's Docker socket; prune runs as an operation of the machine.
    public static func live(backend: Backend) -> Self {
        VolumesClient(
            list: { machine in
                let port = try await backend.dockerPort(machine)
                let volumes = try await deskErrors { try await port.volumes() }
                await backend.store.setVolumes(volumes, of: machine)
                return volumes
            },
            create: { machine, name in
                let port = try await backend.dockerPort(machine)
                let volume = try await deskErrors { try await port.createVolume(name) }
                await backend.refreshVolumes(machine)
                return volume
            },
            remove: { machine, name, force in
                let port = try await backend.dockerPort(machine)
                try await deskErrors { try await port.removeVolume(name, force: force) }
                await backend.refreshVolumes(machine)
            },
            prune: { machine in
                let port = try await backend.dockerPort(machine)
                let result = try await backend.queue.run(.prune, machine: machine, subject: "volumes") { report in
                    let result = try await port.pruneVolumes()
                    report.line("Removed \(result.deleted.count) volumes")
                    return result
                }
                await backend.refreshVolumes(machine)
                return result
            },
            openHelper: { machine, volume in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.createVolumeHelper(volume) }
            },
            closeHelper: { machine, id in
                guard let port = try? await backend.dockerPort(machine) else { return }
                await port.removeScratch(id)
            },
            importArchive: { machine, name, file in
                relay { continuation in
                    let port = try await backend.dockerPort(machine)
                    for try await progress in port.importVolume(name, from: file) { continuation.yield(progress) }
                    await backend.refreshVolumes(machine)
                }
            }
        )
    }
}
