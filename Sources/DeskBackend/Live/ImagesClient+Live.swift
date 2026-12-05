import DeskKit
import Foundation

extension ImagesClient {
    /// The live ImagesClient. A pull runs as an operation of the machine (its status lines go to the operation and to the caller);
    /// prune runs as an operation too.
    public static func live(backend: Backend) -> Self {
        ImagesClient(
            list: { machine in
                let port = try await backend.dockerPort(machine)
                let images = try await deskErrors { try await port.images() }
                await backend.store.setImages(images, of: machine)
                return images
            },
            pull: { machine, reference in
                relay { continuation in
                    let trimmed = reference.trimmingCharacters(in: .whitespaces)
                    guard !trimmed.isEmpty else { throw DeskError(.invalidInput, "Type an image name, e.g. nginx:latest") }
                    let port = try await backend.dockerPort(machine)
                    try await backend.queue.run(.pull, machine: machine, subject: trimmed) { report in
                        for try await progress in port.pull(trimmed) {
                            continuation.yield(progress)
                            report.line(progress.layer.map { "\($0): \(progress.status)" } ?? progress.status)
                            if let current = progress.currentBytes, let total = progress.totalBytes, total > 0 {
                                report.fraction(Double(current) / Double(total))
                            }
                        }
                    }
                    await backend.refreshImages(machine)
                }
            },
            remove: { machine, id, force in
                let port = try await backend.dockerPort(machine)
                try await deskErrors { try await port.removeImage(id, force: force) }
                await backend.refreshImages(machine)
            },
            prune: { machine, all in
                let port = try await backend.dockerPort(machine)
                let result = try await backend.queue.run(.prune, machine: machine, subject: "images") { report in
                    let result = try await port.pruneImages(all: all)
                    report.line("Removed \(result.deleted.count) images")
                    return result
                }
                await backend.refreshImages(machine)
                return result
            }
        )
    }
}
