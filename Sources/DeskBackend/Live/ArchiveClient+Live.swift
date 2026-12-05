import DeskKit
import Foundation

extension ArchiveClient {
    /// The live ArchiveClient: folders and files inside a container (Docker's archive API).
    public static func live(backend: Backend) -> Self {
        ArchiveClient(
            list: { machine, id, path in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.listDirectory(id, path: path) }
            },
            listing: { machine, id, path in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.listing(id, path: path) }
            },
            read: { machine, id, path, maxBytes in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.readFile(id, path: path, maxBytes: maxBytes) }
            }
        )
    }
}
