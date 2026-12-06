import DeskKit
import Foundation
import Synchronization

/// Migrate from Docker Desktop (D-042, parity C17): Docker Desktop's engine is only read; everything is made on the Colima machine's engine.
/// - images: `GET /images/{name}/get` on Docker Desktop streamed into `POST /images/load` on Colima (chunked, nothing on disk; every platform
///   the image has comes along, arm64 and amd64 alike);
/// - volumes: a new volume with the same labels on Colima, then a helper container on each side (`VolumeHelper`, label
///   `cx.castle.colima-desk.helper`, removed after) and the volume's tar streamed from one archive API into the other;
/// - containers: `inspect` → `create` with the same image, command, environment, ports, mounts, restart policy, labels (Compose's too, so the
///   group shows) and networks (user networks made first when missing). Never started.
public struct DockerMigration: Sendable {
    public let source: DockerEngine
    public let target: DockerEngine

    public init(source: DockerEngine, target: DockerEngine) {
        self.source = source
        self.target = target
    }

    // MARK: Read

    /// Whether Docker Desktop's engine answers (`/_ping`).
    public static func answers(_ engine: DockerEngine) async -> Bool {
        (try? await engine.http.send(HTTPRequest(method: "GET", target: "/_ping"), timeout: .seconds(3)))?.head.status == 200
    }

    /// What Docker Desktop has: tagged images, volumes with their sizes, containers (helpers left out).
    public func inventory() async throws -> MigrationInventory {
        MigrationInventory(images: try await Self.images(source), volumes: try await Self.volumes(source), containers: try await Self.containers(source))
    }

    /// The names already on the Colima machine.
    public func targetNames() async throws -> MigrationTargetNames {
        let images = try await Self.images(target)
        let volumes = try await target.getJSON(VolumeList.self, "/volumes")
        let containers = try await target.getJSON([ContainerRow].self, "/containers/json?all=1")
        return MigrationTargetNames(imageTags: Set(images.flatMap(\.tags)), volumes: Set((volumes.volumes ?? []).map(\.name)),
                                    containers: Set(containers.compactMap { $0.names?.first.map { String($0.drop { $0 == "/" }) } }))
    }

    struct ImageRow: Decodable {
        let id: String
        let repoTags: [String]?
        let size: Int64?
    }

    struct VolumeRow: Decodable {
        let name: String
        let labels: [String: String]?
        let usageData: Usage?
        struct Usage: Decodable { let size: Int64? }
    }

    struct VolumeList: Decodable { let volumes: [VolumeRow]? }
    struct DiskUsage: Decodable { let volumes: [VolumeRow]? }

    struct ContainerRow: Decodable {
        let id: String
        let names: [String]?
        let image: String?
        let labels: [String: String]?
        let mounts: [Mount]?
        let networkSettings: Networks?
        struct Mount: Decodable {
            let type: String?
            let name: String?
            let source: String?
        }
        struct Networks: Decodable { let networks: [String: AnyDecodable]? }
    }

    struct AnyDecodable: Decodable { init(from decoder: any Decoder) throws {} }

    static let builtInNetworks: Set<String> = ["bridge", "host", "none", "default"]

    static func images(_ engine: DockerEngine) async throws -> [MigrationImage] {
        let rows = try await engine.getJSON([ImageRow].self, "/images/json")
        return rows.compactMap { row in
            let tags = (row.repoTags ?? []).filter { $0 != "<none>:<none>" }
            return tags.isEmpty ? nil : MigrationImage(id: row.id, tags: tags.sorted(), size: row.size ?? 0)
        }
    }

    static func volumes(_ engine: DockerEngine) async throws -> [MigrationVolume] {
        // `system df` has the sizes; when it fails (an old engine), the plain list without them.
        var rows = (try? await engine.getJSON(DiskUsage.self, "/system/df"))?.volumes
        if rows == nil { rows = try await engine.getJSON(VolumeList.self, "/volumes").volumes }
        return (rows ?? []).map { MigrationVolume(name: $0.name, size: max(0, $0.usageData?.size ?? 0), labels: $0.labels ?? [:]) }
    }

    static func containers(_ engine: DockerEngine) async throws -> [MigrationContainer] {
        let rows = try await engine.getJSON([ContainerRow].self, "/containers/json?all=1")
        return rows.compactMap { row in
            let labels = row.labels ?? [:]
            guard labels[VolumeHelper.label] == nil, let name = row.names?.first.map({ String($0.drop { $0 == "/" }) }) else { return nil }
            let mounts = row.mounts ?? []
            return MigrationContainer(
                id: row.id, name: name, image: row.image ?? "", project: labels["com.docker.compose.project"],
                bindPaths: mounts.filter { $0.type == "bind" }.compactMap(\.source),
                volumes: mounts.filter { $0.type == "volume" }.compactMap(\.name),
                networks: (row.networkSettings?.networks.map { Array($0.keys) } ?? []).filter { !builtInNetworks.contains($0) }.sorted())
        }
    }

    // MARK: Copy

    /// Copies one item; `progress` gets the bytes moved so far.
    public func copy(_ item: MigrationItem, progress: @escaping @Sendable (Int64) -> Void) async throws {
        switch item.source {
        case .image(let image): try await copyImage(image, progress: progress)
        case .volume(let volume): try await copyVolume(volume, progress: progress)
        case .container(let container): try await createContainer(container)
        }
    }

    /// `docker save` on Docker Desktop piped into `docker load` on Colima, piece by piece.
    public func copyImage(_ image: MigrationImage, progress: @escaping @Sendable (Int64) -> Void) async throws {
        let response = try await source.stream("GET", "/images/\(DockerImages.path(image.tags.first ?? image.id))/get")
        let answer = try await target.uploadStream("POST", "/images/load?quiet=1", contentType: "application/x-tar", body: response.body, allowed: [200],
                                                   progress: progress)
        do { _ = try DockerImages.loaded(Data(answer.body)) } catch {
            throw DeskError(.commandFailed, "Colima could not load \(image.name): \(DeskError.wrap(error).message)")
        }
        // The archive names every tag; an image saved by its id (no tag) comes back untagged: tag it again.
        for tag in image.tags.dropFirst() where !(try await hasImage(tag)) { try await self.tag(image.tags[0], as: tag) }
    }

    private func hasImage(_ reference: String) async throws -> Bool {
        let response = try await target.send("GET", "/images/\(DockerImages.path(reference))/json", allowed: [200, 404])
        return response.head.status == 200
    }

    private func tag(_ reference: String, as newTag: String) async throws {
        let parsed = ImageReference(newTag)
        let repo = parsed?.repository ?? newTag, version = parsed?.tag ?? ImageReference.defaultTag
        _ = try await target.send("POST", "/images/\(DockerImages.path(reference))/tag?repo=\(DockerEngine.queryValue(repo))&tag=\(DockerEngine.queryValue(version))",
                                  allowed: [200, 201])
    }

    /// A new volume of the same name and labels on Colima, filled through a helper container on each side. A failed copy removes the new volume.
    public func copyVolume(_ volume: MigrationVolume, progress: @escaping @Sendable (Int64) -> Void) async throws {
        struct Create: Encodable {
            let name: String
            let labels: [String: String]
            enum CodingKeys: String, CodingKey { case name = "Name", labels = "Labels" }
        }
        _ = try await target.postJSON("/volumes/create", body: Create(name: volume.name, labels: volume.labels), allowed: [200, 201])
        do {
            let from = VolumeHelper(engine: source), into = VolumeHelper(engine: target)
            try await from.with(volume.name) { sourceID in
                try await into.with(volume.name) { targetID in
                    // The tar of /volume holds `volume/<files>`; unpacked at / of the target helper it lands in its /volume mount.
                    let tar = try await source.stream("GET", "/containers/\(DockerEngine.escape(sourceID))/archive?path=\(DockerEngine.queryValue(VolumeHelper.mountPath))")
                    _ = try await target.uploadStream("PUT", "/containers/\(DockerEngine.escape(targetID))/archive?path=%2F", contentType: "application/x-tar",
                                                      body: tar.body, allowed: [200], progress: progress)
                }
            }
        } catch {
            _ = try? await target.send("DELETE", "/volumes/\(DockerEngine.escape(volume.name))?force=1", allowed: [204, 404])
            throw error
        }
    }

    /// Re-creates the container on Colima from Docker Desktop's `inspect`, stopped. Its user networks are made first when missing.
    public func createContainer(_ container: MigrationContainer) async throws {
        let inspect = try await source.send("GET", "/containers/\(DockerEngine.escape(container.id))/json", allowed: [200])
        guard let json = try JSONSerialization.jsonObject(with: Data(inspect.body)) as? [String: Any] else { throw DeskError.invalidResponse("inspect") }
        let networks = Self.networks(of: json)
        for name in networks { try await ensureNetwork(name) }
        let body = Self.createBody(from: json)
        let data = try JSONSerialization.data(withJSONObject: body, options: [.sortedKeys])
        _ = try await target.send("POST", "/containers/create?name=\(DockerEngine.queryValue(container.name))", body: Array(data), allowed: [201])
        // `create` takes one network; the others are joined after.
        for name in networks.dropFirst() {
            let connect = try JSONSerialization.data(withJSONObject: ["Container": container.name, "EndpointConfig": Self.endpoint(of: json, network: name)])
            _ = try await target.send("POST", "/networks/\(DockerEngine.escape(name))/connect", body: Array(connect), allowed: [200])
        }
    }

    /// The user networks of an inspected container, the one of `NetworkMode` first.
    static func networks(of json: [String: Any]) -> [String] {
        let attached = ((json["NetworkSettings"] as? [String: Any])?["Networks"] as? [String: Any]).map { Array($0.keys) } ?? []
        let mode = (json["HostConfig"] as? [String: Any])?["NetworkMode"] as? String
        var ordered = attached.filter { !builtInNetworks.contains($0) }.sorted()
        if let mode, let index = ordered.firstIndex(of: mode) { ordered.insert(ordered.remove(at: index), at: 0) }
        return ordered
    }

    static func endpoint(of json: [String: Any], network: String) -> [String: Any] {
        let id = String((json["Id"] as? String ?? "").prefix(12))
        let settings = ((json["NetworkSettings"] as? [String: Any])?["Networks"] as? [String: Any])?[network] as? [String: Any]
        let aliases = (settings?["Aliases"] as? [String] ?? []).filter { $0 != id }
        return aliases.isEmpty ? [:] : ["Aliases": aliases]
    }

    /// The create body: the container's settings, never its identity (id, hostname, state) or runtime facts.
    static func createBody(from json: [String: Any]) -> [String: Any] {
        let config = json["Config"] as? [String: Any] ?? [:]
        let host = json["HostConfig"] as? [String: Any] ?? [:]
        var body: [String: Any] = [:]
        for key in ["Image", "Env", "Cmd", "Entrypoint", "WorkingDir", "Labels", "ExposedPorts", "Tty", "OpenStdin", "StdinOnce", "User", "StopSignal", "Healthcheck"] {
            if let value = config[key], !(value is NSNull) { body[key] = value }
        }
        var hostConfig: [String: Any] = [:]
        for key in ["PortBindings", "RestartPolicy", "Privileged", "CapAdd", "CapDrop", "ExtraHosts", "Init", "ShmSize", "Memory", "NanoCpus", "LogConfig"] {
            if let value = host[key], !(value is NSNull) { hostConfig[key] = value }
        }
        // Mounts by kind: a volume by its name, a host folder by its path (it must be shared with the machine to work).
        var binds: [String] = []
        for mount in json["Mounts"] as? [[String: Any]] ?? [] {
            let destination = mount["Destination"] as? String ?? ""
            let readOnly = (mount["RW"] as? Bool) == false ? ":ro" : ""
            switch mount["Type"] as? String {
            case "volume": if let name = mount["Name"] as? String { binds.append("\(name):\(destination)\(readOnly)") }
            case "bind": if let path = mount["Source"] as? String { binds.append("\(path):\(destination)\(readOnly)") }
            default: break
            }
        }
        if !binds.isEmpty { hostConfig["Binds"] = binds }
        let networks = Self.networks(of: json)
        if let first = networks.first {
            hostConfig["NetworkMode"] = first
            let endpoint = Self.endpoint(of: json, network: first)
            body["NetworkingConfig"] = ["EndpointsConfig": [first: endpoint]]
        } else if let mode = host["NetworkMode"] as? String, ["host", "none"].contains(mode) {
            hostConfig["NetworkMode"] = mode
        }
        body["HostConfig"] = hostConfig
        return body
    }

    /// Makes a user network on Colima like Docker Desktop's (driver, labels, internal, attachable; Docker picks the subnet) when it is missing.
    func ensureNetwork(_ name: String) async throws {
        let there = try await target.send("GET", "/networks/\(DockerEngine.escape(name))", allowed: [200, 404])
        guard there.head.status == 404 else { return }
        let original = try await source.send("GET", "/networks/\(DockerEngine.escape(name))", allowed: [200])
        let json = (try? JSONSerialization.jsonObject(with: Data(original.body)) as? [String: Any]) ?? [:]
        var body: [String: Any] = ["Name": name, "Driver": json["Driver"] as? String ?? "bridge"]
        for key in ["Labels", "Internal", "Attachable", "EnableIPv6", "Options"] {
            if let value = json[key], !(value is NSNull) { body[key] = value }
        }
        let data = try JSONSerialization.data(withJSONObject: body, options: [.sortedKeys])
        _ = try await target.send("POST", "/networks/create", body: Array(data), allowed: [201])
    }
}
