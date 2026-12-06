import DeskKit
import Foundation

/// A temporary container of an image for its Terminal tab (parity I4): created with a shell as its process (kept alive by an open stdin),
/// started, and removed when the tab closes. An image without /bin/sh says so in plain words.
public struct ImageScratch: Sendable {
    let engine: DockerEngine
    /// Marks the temporary containers (the same label as the volume helpers).
    public static let label = VolumeHelper.label

    public init(engine: DockerEngine) { self.engine = engine }

    /// A container of the image that is created and never started: the archive API reads its files (the image's Files tab).
    public func create(_ reference: String) async throws -> String {
        struct Body: Encodable {
            let image: String
            let cmd: [String]
            let labels: [String: String]
            enum CodingKeys: String, CodingKey { case image = "Image", cmd = "Cmd", labels = "Labels" }
        }
        let response = try await engine.postJSON("/containers/create", body: Body(image: reference, cmd: ["true"], labels: [Self.label: "image-files"]), allowed: [201])
        struct Created: Decodable {
            let id: String
            enum CodingKeys: String, CodingKey { case id = "Id" }
        }
        guard let id = (try? JSONDecoder().decode(Created.self, from: Data(response.body)))?.id else { throw DeskError.invalidResponse("/containers/create") }
        return id
    }

    public func start(_ reference: String) async throws -> String {
        struct Body: Encodable {
            struct Host: Encodable {
                let autoRemove: Bool
                enum CodingKeys: String, CodingKey { case autoRemove = "AutoRemove" }
            }
            let image: String
            let entrypoint: [String]
            let cmd: [String]
            let tty: Bool
            let openStdin: Bool
            let labels: [String: String]
            let hostConfig: Host
            enum CodingKeys: String, CodingKey {
                case image = "Image", entrypoint = "Entrypoint", cmd = "Cmd", tty = "Tty", openStdin = "OpenStdin", labels = "Labels", hostConfig = "HostConfig"
            }
        }
        let body = Body(image: reference, entrypoint: ["/bin/sh"], cmd: [], tty: true, openStdin: true, labels: [Self.label: "image"], hostConfig: .init(autoRemove: false))
        let response = try await engine.postJSON("/containers/create", body: body, allowed: [201])
        struct Created: Decodable {
            let id: String
            enum CodingKeys: String, CodingKey { case id = "Id" }
        }
        guard let id = (try? JSONDecoder().decode(Created.self, from: Data(response.body)))?.id else { throw DeskError.invalidResponse("/containers/create") }
        do {
            _ = try await engine.send("POST", "/containers/\(DockerEngine.escape(id))/start", allowed: [204, 304])
        } catch {
            await remove(id)
            let message = DeskError.wrap(error).message
            if message.contains("/bin/sh") || message.contains("no such file") || message.contains("executable file not found") {
                throw DeskError(.commandFailed, "\(reference) has no shell (/bin/sh), so it has no terminal", recovery: "Use the Files tab to look inside it")
            }
            throw error
        }
        return id
    }

    public func remove(_ id: String) async {
        _ = try? await engine.send("DELETE", "/containers/\(DockerEngine.escape(id))?force=1&v=1", allowed: [204, 404])
    }
}
