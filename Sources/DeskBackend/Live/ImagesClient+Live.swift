import DeskEngine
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
                        var tracker = PullTracker()
                        for try await progress in port.pull(trimmed) {
                            continuation.yield(progress)
                            let update = tracker.add(progress)
                            if let line = update.line { report.line(line) }
                            if let fraction = update.fraction { report.fraction(fraction) }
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
            },
            search: { term, limit in
                let trimmed = term.trimmingCharacters(in: .whitespaces)
                guard !trimmed.isEmpty else { throw DeskError(.invalidInput, "Type something to search for, e.g. nginx") }
                return try await deskErrors { try await FakeHubFetcher.catalog().search(trimmed, limit: limit) }
                    .map { HubImage(name: $0.name, description: $0.description, stars: $0.starCount, official: $0.isOfficial) }
            },
            load: { machine, file in
                relay { continuation in
                    let port = try await backend.dockerPort(machine)
                    for try await progress in port.loadImage(from: file) { continuation.yield(progress) }
                    await backend.refreshImages(machine)
                }
            },
            startScratch: { machine, reference in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.startScratch(image: reference) }
            },
            createScratch: { machine, reference in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.createScratch(image: reference) }
            },
            removeScratch: { machine, id in
                guard let port = try? await backend.dockerPort(machine) else { return }
                await port.removeScratch(id)
            },
            tags: { repository in
                guard let reference = ImageReference(repository.trimmingCharacters(in: .whitespaces)) else {
                    throw DeskError(.invalidInput, "\(repository) is not a valid image name")
                }
                let tags = try await deskErrors { try await FakeHubFetcher.catalog().tags(of: reference) } ?? []
                return tags.map { tag in
                    HubTag(name: tag.name, lastUpdated: tag.lastUpdated,
                           platforms: tag.platforms.map { ([$0.os, $0.architecture] + ($0.variant.map { [$0] } ?? [])).joined(separator: "/") })
                }
            }
        )
    }
}


/// Overall progress of a pull from the per-layer events: one operation line per layer and status (not per byte event), and a fraction
/// that sums the layers' downloaded bytes over their total bytes and never goes back.
struct PullTracker {
    private var lastStatus: [String: String] = [:]
    private var current: [String: Int64] = [:]
    private var total: [String: Int64] = [:]
    private var best = 0.0

    mutating func add(_ progress: PullProgress) -> (line: String?, fraction: Double?) {
        let key = progress.layer ?? ""
        var line: String?
        if lastStatus[key] != progress.status {
            lastStatus[key] = progress.status
            line = progress.layer.map { "\($0): \(progress.status)" } ?? progress.status
        }
        var fraction: Double?
        if progress.layer != nil, progress.status.hasPrefix("Download"), let done = progress.currentBytes, let all = progress.totalBytes, all > 0 {
            current[key] = min(done, all)
            total[key] = all
            let sum = total.values.reduce(0, +)
            let value = Double(current.values.reduce(0, +)) / Double(sum)
            if value > best { best = value; fraction = value }
        } else if progress.status.hasPrefix("Download complete"), let all = total[progress.layer ?? ""] {
            current[key] = all
        }
        return (line, fraction)
    }
}
