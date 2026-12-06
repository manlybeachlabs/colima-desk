import DeskKit
import Foundation

/// New Container on the Engine API: the image check, the pull when it is missing, and `POST /containers/create?name=&platform=`.
extension DockerContainers {
    /// Streams the steps of a create. The image is looked up first (`GET /images/{ref}/json`); a 404 pulls it with the spec's
    /// platform, relaying the pull progress. A taken name fails with `.inUse` (409); the stream ends after `.created(id:)`.
    public func create(_ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error> {
        let engine = engine
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    if try await !Self.hasImage(spec.image, engine: engine) {
                        try await Self.pull(spec.image, platform: spec.platform, engine: engine) { continuation.yield(.pulling($0)) }
                    }
                    continuation.yield(.creating)
                    let id = try await Self.createContainer(spec, engine: engine)
                    continuation.yield(.created(id: id))
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: DeskError(.cancelled, "Creating a container from \(spec.image) was cancelled"))
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// The image's exposed ports, each published on the same host port; empty when the machine does not have the image.
    public func exposedPorts(_ image: String) async throws -> [ContainerCreateSpec.PortMapping] {
        let response = try await engine.send("GET", "/images/\(DockerEngine.escape(image))/json", allowed: [200, 404])
        guard response.head.status == 200 else { return [] }
        let config = try JSONDecoder().decode(ImageInspectBody.self, from: Data(response.body)).config
        return Self.mappings(exposed: config?.exposedPorts.map { Array($0.keys) } ?? [])
    }

    /// `["80/tcp", "53/udp"]` → mappings sorted by port, host port = container port.
    static func mappings(exposed keys: [String]) -> [ContainerCreateSpec.PortMapping] {
        keys.compactMap { key -> ContainerCreateSpec.PortMapping? in
            let parts = key.split(separator: "/")
            guard let port = parts.first.flatMap({ Int($0) }) else { return nil }
            return ContainerCreateSpec.PortMapping(hostPort: port, containerPort: port, proto: parts.count > 1 ? String(parts[1]) : "tcp")
        }
        .sorted { ($0.containerPort, $0.proto) < ($1.containerPort, $1.proto) }
    }

    // MARK: Steps

    static func hasImage(_ image: String, engine: DockerEngine) async throws -> Bool {
        let response = try await engine.send("GET", "/images/\(DockerEngine.escape(image))/json", allowed: [200, 404])
        return response.head.status == 200
    }

    static func pull(_ image: String, platform: String?, engine: DockerEngine, progress: (PullProgress) -> Void) async throws {
        guard let reference = ImageReference(image) else {
            throw DeskError(.invalidInput, "“\(image)” is not a valid image name", recovery: "Use a name like nginx:latest or ghcr.io/owner/app:1.0")
        }
        let parameters = reference.pullParameters
        var target = "/images/create?fromImage=\(DockerEngine.queryValue(parameters.fromImage))&tag=\(DockerEngine.queryValue(parameters.tag))"
        if let platform { target += "&platform=\(DockerEngine.queryValue(platform))" }
        let response: HTTPStreamingResponse
        do {
            response = try await engine.stream("POST", target)
        } catch let error as DeskError where error.code == .containerNotFound || error.code == .imageNotFound || error.code == .permissionDenied {
            throw DeskError(.imageNotFound, error.message, recovery: DockerImages.pullRecovery)
        }
        var decoder = PullMessageDecoder()
        func deliver(_ messages: [PullMessage]) throws {
            for message in messages {
                if let error = message.error { throw DockerImages.pullError(error, reference: image) }
                if let line = message.progress { progress(line) }
            }
        }
        for try await bytes in response.body {
            try Task.checkCancellation()
            try deliver(decoder.feed(bytes))
        }
        try deliver(decoder.flush())
    }

    static func createContainer(_ spec: ContainerCreateSpec, engine: DockerEngine) async throws -> String {
        var target = "/containers/create"
        var query: [String] = []
        if let name = spec.name, !name.isEmpty { query.append("name=\(DockerEngine.queryValue(name))") }
        if let platform = spec.platform { query.append("platform=\(DockerEngine.queryValue(platform))") }
        if !query.isEmpty { target += "?" + query.joined(separator: "&") }
        do {
            let response = try await engine.postJSON(target, body: CreateBody(spec), allowed: [201])
            return try JSONDecoder().decode(CreatedBody.self, from: Data(response.body)).id
        } catch let error as DeskError where error.code == .inUse {
            throw DeskError(.inUse, "A container named \(spec.name ?? "") already exists", recovery: "Pick another name, or leave it empty")
        } catch let error as DeskError where error.code == .containerNotFound || error.code == .imageNotFound {
            throw DeskError(.imageNotFound, error.message, recovery: DockerImages.pullRecovery)
        }
    }

    // MARK: Payloads

    /// The create body, with the Engine API's keys (only what the spec sets; the engine fills the rest from the image).
    struct CreateBody: Encodable {
        struct Binding: Encodable, Equatable {
            let hostPort: String
            enum CodingKeys: String, CodingKey { case hostPort = "HostPort" }
        }
        struct RestartPolicy: Encodable, Equatable {
            let name: String
            enum CodingKeys: String, CodingKey { case name = "Name" }
        }
        struct HostConfig: Encodable {
            let autoRemove: Bool
            let restartPolicy: RestartPolicy
            let privileged: Bool
            let portBindings: [String: [Binding]]?
            let binds: [String]?
            enum CodingKeys: String, CodingKey {
                case autoRemove = "AutoRemove", restartPolicy = "RestartPolicy", privileged = "Privileged", portBindings = "PortBindings", binds = "Binds"
            }
        }
        struct Empty: Encodable, Equatable {}

        let image: String
        let env: [String]?
        let cmd: [String]?
        let entrypoint: [String]?
        let workingDir: String?
        let exposedPorts: [String: Empty]?
        let hostConfig: HostConfig
        enum CodingKeys: String, CodingKey {
            case image = "Image", env = "Env", cmd = "Cmd", entrypoint = "Entrypoint", workingDir = "WorkingDir", exposedPorts = "ExposedPorts"
            case hostConfig = "HostConfig"
        }

        init(_ spec: ContainerCreateSpec) {
            image = spec.image
            env = spec.env.isEmpty ? nil : spec.env
            cmd = spec.cmd.isEmpty ? nil : spec.cmd
            entrypoint = spec.entrypoint.isEmpty ? nil : spec.entrypoint
            workingDir = spec.workingDir.flatMap { $0.isEmpty ? nil : $0 }
            var exposed: [String: Empty] = [:]
            var bindings: [String: [Binding]] = [:]
            for port in spec.ports {
                exposed[port.key] = Empty()
                bindings[port.key, default: []].append(Binding(hostPort: String(port.hostPort)))
            }
            exposedPorts = exposed.isEmpty ? nil : exposed
            // Docker refuses AutoRemove with a restart policy: Remove after stop wins.
            hostConfig = HostConfig(autoRemove: spec.autoRemove, restartPolicy: RestartPolicy(name: spec.autoRemove ? "no" : spec.restartPolicy),
                                    privileged: spec.privileged, portBindings: bindings.isEmpty ? nil : bindings,
                                    binds: spec.binds.isEmpty ? nil : spec.binds.map(\.text))
        }
    }

    struct CreatedBody: Decodable {
        let id: String
        enum CodingKeys: String, CodingKey { case id = "Id" }
    }

    struct ImageInspectBody: Decodable {
        struct Config: Decodable {
            let exposedPorts: [String: EmptyObject]?
            enum CodingKeys: String, CodingKey { case exposedPorts = "ExposedPorts" }
        }
        struct EmptyObject: Decodable {}
        let config: Config?
        enum CodingKeys: String, CodingKey { case config = "Config" }
    }
}
