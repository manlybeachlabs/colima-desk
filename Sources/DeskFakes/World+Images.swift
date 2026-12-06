import DeskKit
import Foundation

// Images: 11 tagged images and one dangling one in busy-20; pull with layer progress.
extension World {
    static let imageSizes: [String: Int64] = [
        "nginx:1.27": 192 << 20, "node:22-alpine": 160 << 20, "postgres:16": 438 << 20, "redis:7": 117 << 20, "python:3.12-slim": 155 << 20,
        "wordpress:6": 702 << 20, "mysql:8.4": 603 << 20, "alpine:3.20": 8 << 20, "prom/prometheus:v3.0.0": 300 << 20,
        "grafana/grafana:11.3.0": 473 << 20, "ubuntu:24.04": 101 << 20,
    ]

    static func busyImages(_ containers: [Container]) -> [ContainerImage] {
        var images = imageSizes.keys.sorted().enumerated().map { offset, tag in
            ContainerImage(id: "sha256:" + Fake.id(tag), tags: [tag], sizeBytes: imageSizes[tag] ?? 0, created: Fake.ago(Double(offset + 1) * 86_400 * 3),
                           containers: containers.filter { $0.image == tag }.count, architecture: tag == "mysql:8.4" ? "amd64" : "arm64")
        }
        images.append(ContainerImage(id: "sha256:" + Fake.id("dangling"), tags: [], sizeBytes: 88 << 20, created: Fake.ago(86_400 * 40)))
        return images
    }

    func listImages(_ machine: String) throws -> [ContainerImage] {
        machines[try running(machine)].images
    }

    func pullImage(_ machine: String, _ reference: String, _ continuation: AsyncThrowingStream<PullProgress, any Error>.Continuation) async throws {
        _ = try running(machine)
        let tag = reference.contains(":") ? reference : reference + ":latest"
        let op = beginOperation(.pull, machine: machine, subject: tag)
        func send(_ p: PullProgress) {
            continuation.yield(p)
            progress(op, p.layer.map { "\($0): \(p.status)" } ?? p.status)
        }
        if reference.contains("does-not-exist") {
            let error = DeskError(.imageNotFound, "pull access denied for \(reference), repository does not exist", recovery: "Check the name")
            finishOperation(op, error: error)
            throw error
        }
        send(PullProgress(status: "Pulling from \(tag.split(separator: ":").first.map(String.init) ?? tag)"))
        let layers = (0..<3).map { String(Fake.id(tag + "\($0)").prefix(12)) }
        let total: Int64 = 8 << 20
        for layer in layers {
            send(PullProgress(layer: layer, status: "Pulling fs layer"))
        }
        for layer in layers {
            for step in 1...4 {
                await pause()
                if isCancelled(op) { throw DeskError(.cancelled, "Pull of \(tag) was cancelled") }
                send(PullProgress(layer: layer, status: "Downloading", currentBytes: total * Int64(step) / 4, totalBytes: total))
            }
            send(PullProgress(layer: layer, status: "Pull complete"))
        }
        send(PullProgress(status: "Digest: sha256:\(Fake.id(tag + "digest"))"))
        send(PullProgress(status: "Status: Downloaded newer image for \(tag)"))
        if let m = machines.firstIndex(where: { $0.machine.name == machine }), !machines[m].images.contains(where: { $0.tags.contains(tag) }) {
            machines[m].images.append(ContainerImage(id: "sha256:" + Fake.id(tag), tags: [tag], sizeBytes: total * 3, created: Fake.epoch))
        }
        finishOperation(op)
    }

    func removeImage(_ machine: String, _ id: String, force: Bool) throws {
        let m = try running(machine)
        guard let i = machines[m].images.firstIndex(where: { $0.id == id || $0.tags.contains(id) || $0.shortID == id }) else {
            throw DeskError(.imageNotFound, "No image \(id)")
        }
        if machines[m].images[i].containers > 0 && !force {
            throw DeskError(.inUse, "Image \(id) is used by \(machines[m].images[i].containers) containers", recovery: "Remove the containers first or remove with force")
        }
        // A reference removes that tag only while the image has others (like `docker rmi redis:7`); the last tag, an id or a short id removes the image.
        if machines[m].images[i].tags.contains(id), machines[m].images[i].tags.count > 1 {
            machines[m].images[i].tags.removeAll { $0 == id }
            return
        }
        machines[m].images.remove(at: i)
    }

    func pruneImages(_ machine: String, all: Bool) throws -> PruneResult {
        let m = try running(machine)
        let gone = machines[m].images.filter { all ? $0.containers == 0 : $0.isDangling }
        machines[m].images.removeAll { image in gone.contains(where: { $0.id == image.id }) }
        return PruneResult(deleted: gone.map(\.id), reclaimedBytes: gone.reduce(0) { $0 + $1.sizeBytes })
    }
}

extension ImagesClient {
    public static func fake(_ world: World) -> Self {
        ImagesClient(
            list: { try await world.listImages($0) },
            pull: { machine, reference in world.stream { try await world.pullImage(machine, reference, $0) } },
            remove: { try await world.removeImage($0, $1, force: $2) },
            prune: { try await world.pruneImages($0, all: $1) },
            search: { term, limit in
                try await world.check()
                let wanted = term.lowercased()
                return Array(World.hubCatalog.filter { wanted.isEmpty || $0.name.contains(wanted) || $0.description.lowercased().contains(wanted) }.prefix(limit))
            },
            load: { machine, file in world.stream { try await world.loadImage(machine, file, $0) } },
            startScratch: { machine, reference in
                // The fake world's terminals answer for any id: the temporary container is not listed.
                _ = try await world.listImages(machine)
                return "scratch-" + Fake.id(reference)
            },
            createScratch: { machine, reference in
                _ = try await world.listImages(machine)
                return "scratch-" + Fake.id(reference)
            },
            removeScratch: { _, _ in },
            tags: { repository in
                try await world.check()
                let name = repository.split(separator: ":").first.map(String.init) ?? repository
                guard World.hubCatalog.contains(where: { $0.name == name }) else { return [] }
                return ["latest", "1.27", "1.27-alpine", "1.26"].enumerated().map { offset, tag in
                    HubTag(name: tag, lastUpdated: Fake.ago(Double(offset) * 86_400 * 9), platforms: ["linux/amd64", "linux/arm64"])
                }
            }
        )
    }
}

extension World {
    /// Docker Hub as the fake world sees it: a few well-known repositories, official ones first.
    static let hubCatalog: [HubImage] = [
        HubImage(name: "nginx", description: "Official build of Nginx.", stars: 20_900, official: true),
        HubImage(name: "node", description: "Node.js is a JavaScript-based platform for server-side and networking applications.", stars: 13_900, official: true),
        HubImage(name: "postgres", description: "The PostgreSQL object-relational database system.", stars: 14_200, official: true),
        HubImage(name: "redis", description: "Redis is the world's fastest data platform.", stars: 13_000, official: true),
        HubImage(name: "alpine", description: "A minimal Docker image based on Alpine Linux.", stars: 11_300, official: true),
        HubImage(name: "grafana/grafana", description: "The open-source platform for monitoring and observability.", stars: 3_400),
        HubImage(name: "bitnami/nginx", description: "Bitnami container image for NGINX.", stars: 190),
    ]
}

extension World {
    /// Import (load): the file's name names the image ("hello-import.tar" loads "hello-import:latest"); a file that is not a .tar is refused
    /// as Docker refuses an archive it cannot read.
    func loadImage(_ machine: String, _ file: URL, _ continuation: AsyncThrowingStream<UploadProgress, any Error>.Continuation) async throws {
        let m = try running(machine)
        let total = Int64((try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value ?? (4 << 20))
        for step in 0...4 {
            await pause()
            continuation.yield(UploadProgress(sentBytes: total * Int64(step) / 4, totalBytes: total))
        }
        guard file.pathExtension.lowercased() == "tar" else {
            throw DeskError(.invalidInput, "Docker could not load this file: unexpected EOF", recovery: "Choose an archive made by docker save")
        }
        let reference = file.deletingPathExtension().lastPathComponent + ":latest"
        if !machines[m].images.contains(where: { $0.tags.contains(reference) }) {
            machines[m].images.append(ContainerImage(id: "sha256:" + Fake.id(reference), tags: [reference], sizeBytes: max(total, 1 << 20), created: Fake.epoch, architecture: "arm64"))
        }
        continuation.yield(UploadProgress(sentBytes: total, totalBytes: total, made: [reference]))
    }
}
