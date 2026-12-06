import DeskKit
import Foundation
import Synchronization

/// A helper container for a volume: created (never started) with the volume at `/volume`, so the archive API reaches the volume's files
/// (Import from File… puts an archive in; the volume's Files tab reads). The helper is removed after use. Its image is one the machine
/// already has (busybox or alpine first, else any tagged image); with none, busybox is pulled.
public struct VolumeHelper: Sendable {
    let engine: DockerEngine
    /// Marks the helper containers (a list can leave them out; a crash leaves one that Remove Unused cleans).
    public static let label = "cx.castle.colima-desk.helper"
    public static let mountPath = "/volume"

    public init(engine: DockerEngine) { self.engine = engine }

    /// Runs `body` with the id of a helper container for `volume`, then removes the helper (also when `body` throws).
    public func with<T: Sendable>(_ volume: String, _ body: @Sendable (String) async throws -> T) async throws -> T {
        let id = try await create(volume)
        do {
            let result = try await body(id)
            await remove(id)
            return result
        } catch {
            await remove(id)
            throw error
        }
    }

    public func create(_ volume: String) async throws -> String {
        let image = try await helperImage()
        struct Body: Encodable {
            struct Host: Encodable {
                let binds: [String]
                enum CodingKeys: String, CodingKey { case binds = "Binds" }
            }
            let image: String
            let cmd: [String]
            let labels: [String: String]
            let hostConfig: Host
            enum CodingKeys: String, CodingKey { case image = "Image", cmd = "Cmd", labels = "Labels", hostConfig = "HostConfig" }
        }
        let body = Body(image: image, cmd: ["true"], labels: [Self.label: "volume"], hostConfig: .init(binds: ["\(volume):\(Self.mountPath)"]))
        let response = try await engine.postJSON("/containers/create", body: body, allowed: [201])
        struct Created: Decodable {
            let id: String
            enum CodingKeys: String, CodingKey { case id = "Id" }
        }
        guard let created = try? JSONDecoder().decode(Created.self, from: Data(response.body)) else {
            throw DeskError.invalidResponse("/containers/create")
        }
        return created.id
    }

    public func remove(_ id: String) async {
        _ = try? await engine.send("DELETE", "/containers/\(DockerEngine.escape(id))?force=1&v=0", allowed: [204, 404])
    }

    /// An image the machine has: busybox or alpine first, else any tagged image; pulls busybox when there is none.
    func helperImage() async throws -> String {
        // `getJSON` lowers the first letter of every key ("RepoTags" → "repoTags"): no CodingKeys, or no tag is ever read and busybox is
        // pulled each time (on Docker Desktop, Migrate would leave an image behind).
        struct Row: Decodable {
            let repoTags: [String]?
        }
        let rows = (try? await engine.getJSON([Row].self, "/images/json")) ?? []
        let tags = rows.flatMap { $0.repoTags ?? [] }.filter { $0 != "<none>:<none>" }
        if let small = tags.first(where: { $0.hasPrefix("busybox:") || $0.hasPrefix("alpine:") }) ?? tags.first { return small }
        let response = try await engine.stream("POST", "/images/create?fromImage=busybox&tag=latest")
        for try await _ in response.body {}
        return "busybox:latest"
    }

    /// Puts the archive's files into the volume (`PUT /containers/{id}/archive?path=/volume`), with the bytes sent so far.
    public func put(_ file: URL, into id: String, progress: @escaping @Sendable (Int64, Int64) -> Void) async throws {
        _ = try await engine.upload("PUT", "/containers/\(DockerEngine.escape(id))/archive?path=\(DockerEngine.queryValue(Self.mountPath))", file: file,
                                    allowed: [200], progress: progress)
    }
}

extension DockerVolumes {
    /// Import from File…: a new volume with the archive's files, through a helper container. A failed import removes the volume it made.
    public func importVolume(_ name: String, from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                var made: Volume?
                do {
                    let volume = try await createVolume(name)
                    made = volume
                    let helper = VolumeHelper(engine: engine)
                    let total = Mutex<Int64>(0)
                    try await helper.with(volume.name) { id in
                        try await helper.put(file, into: id) { sent, all in
                            total.withLock { $0 = all }
                            continuation.yield(UploadProgress(sentBytes: sent, totalBytes: all))
                        }
                    }
                    let size = total.withLock { $0 }
                    continuation.yield(UploadProgress(sentBytes: size, totalBytes: size, made: [volume.name]))
                    continuation.finish()
                } catch {
                    if let made { try? await removeVolume(made.name, force: true) }
                    let wrapped = DeskError.wrap(error)
                    if wrapped.code == .invalidInput || wrapped.code == .commandFailed, !wrapped.message.hasPrefix("Docker could not") {
                        continuation.finish(throwing: DeskError(wrapped.code, "Docker could not unpack this file: \(wrapped.message)", recovery: "Choose a .tar archive"))
                    } else {
                        continuation.finish(throwing: wrapped)
                    }
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
