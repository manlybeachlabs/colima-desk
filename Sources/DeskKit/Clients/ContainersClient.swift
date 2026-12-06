import Dependencies
import DependenciesMacros
import Foundation

/// Containers of one machine: list, inspect, actions, logs and events.
/// `liveValue` is set by the app root from DeskBackend (`ContainersClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ContainersClient: Sendable {
    /// Every container of the machine, stopped ones too.
    public var list: @Sendable (_ machine: String) async throws -> [Container]
    public var inspect: @Sendable (_ machine: String, _ id: String) async throws -> ContainerDetails
    public var start: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var stop: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var restart: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var kill: @Sendable (_ machine: String, _ id: String) async throws -> Void
    /// Sends a signal (SIGTERM, SIGHUP, 9, ...) to a running container; `kill` is this with SIGKILL.
    public var killSignal: @Sendable (_ machine: String, _ id: String, _ signal: String) async throws -> Void
    public var pause: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var unpause: @Sendable (_ machine: String, _ id: String) async throws -> Void
    /// An action on every member of a Compose project: dependencies first (stop-like actions: dependents first), members already in the
    /// target state skipped, a result per member (a member that fails does not stop the others). Throws only when there is no such project.
    public var projectAction: @Sendable (_ machine: String, _ project: String, _ action: ContainerAction) async throws -> [ProjectMemberResult]
    /// Removes every member of a Compose project, dependents first; `force` removes running ones too.
    public var removeProject: @Sendable (_ machine: String, _ project: String, _ force: Bool) async throws -> [ProjectMemberResult]
    /// Removes a container; `force` removes a running one too.
    public var remove: @Sendable (_ machine: String, _ id: String, _ force: Bool) async throws -> Void
    /// Log lines; with `follow` it keeps streaming until cancelled.
    public var logs: @Sendable (_ machine: String, _ id: String, _ options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> = { _, _, _ in .finished() }
    /// The machine's Docker events until cancelled.
    public var events: @Sendable (_ machine: String) -> AsyncThrowingStream<ContainerEvent, any Error> = { _ in .finished() }
    /// Creates a container (New Container): pulls the image first when the machine does not have it, then `POST /containers/create`.
    /// The stream ends after `.created(id:)`; a taken name fails with `.inUse`. Starting is a separate `start`.
    /// Ignored by the memberwise init (set it on the value: `client.create = ...`); unset it ends with `notBuiltYet`.
    @DependencyEndpointIgnored
    public var create: @Sendable (_ machine: String, _ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error> = { _, _ in ContainersClient.unbuiltCreate() }
    /// The ports an image exposes (`EXPOSE`), each mapped to the same host port; empty when the machine does not have the image.
    @DependencyEndpointIgnored
    public var exposedPorts: @Sendable (_ machine: String, _ image: String) async throws -> [ContainerCreateSpec.PortMapping] = { _, _ in [] }
}

extension ContainersClient: TestDependencyKey {
    public static let testValue = ContainersClient()
    public static var previewValue: ContainersClient { PreviewWorld.value(ContainersClient.self) ?? ContainersClient() }
}

extension DependencyValues {
    public var containersClient: ContainersClient {
        get { self[ContainersClient.self] }
        set { self[ContainersClient.self] = newValue }
    }
}

// MARK: New Container

/// Everything the New Container sheet sends to the engine (`docker run` without the run): `POST /containers/create?name=&platform=`.
public struct ContainerCreateSpec: Equatable, Hashable, Codable, Sendable {
    /// One published port: `-p hostPort:containerPort/proto`.
    public struct PortMapping: Equatable, Hashable, Codable, Sendable {
        public var hostPort: Int
        public var containerPort: Int
        /// `tcp` or `udp`.
        public var proto: String

        public init(hostPort: Int, containerPort: Int, proto: String = "tcp") {
            self.hostPort = hostPort
            self.containerPort = containerPort
            self.proto = proto
        }

        /// The ExposedPorts / PortBindings key, e.g. `80/tcp`.
        public var key: String { "\(containerPort)/\(proto)" }
    }

    /// One volume or Mac folder: `-v source:target[:ro]`.
    public struct Bind: Equatable, Hashable, Codable, Sendable {
        /// A volume name, or an absolute path on the Mac (inside a folder the machine mounts).
        public var source: String
        /// An absolute path in the container.
        public var target: String
        public var readOnly: Bool

        public init(source: String, target: String, readOnly: Bool = false) {
            self.source = source
            self.target = target
            self.readOnly = readOnly
        }

        /// The HostConfig.Binds entry.
        public var text: String { readOnly ? "\(source):\(target):ro" : "\(source):\(target)" }
    }

    public static let restartPolicies = ["no", "always", "unless-stopped", "on-failure"]
    public static let platforms = ["linux/arm64", "linux/amd64"]

    public var image: String
    /// nil: the engine picks (the machine's own platform).
    public var platform: String?
    /// nil: Docker picks a name.
    public var name: String?
    public var autoRemove: Bool
    /// `no`, `always`, `unless-stopped`, `on-failure`.
    public var restartPolicy: String
    public var ports: [PortMapping]
    /// `KEY=value` lines.
    public var env: [String]
    public var binds: [Bind]
    /// Empty: the image's CMD.
    public var cmd: [String]
    /// Empty: the image's ENTRYPOINT.
    public var entrypoint: [String]
    /// nil: the image's WORKDIR.
    public var workingDir: String?
    public var privileged: Bool

    public init(image: String, platform: String? = nil, name: String? = nil, autoRemove: Bool = false, restartPolicy: String = "no",
                ports: [PortMapping] = [], env: [String] = [], binds: [Bind] = [], cmd: [String] = [], entrypoint: [String] = [],
                workingDir: String? = nil, privileged: Bool = false) {
        self.image = image
        self.platform = platform
        self.name = name
        self.autoRemove = autoRemove
        self.restartPolicy = restartPolicy
        self.ports = ports
        self.env = env
        self.binds = binds
        self.cmd = cmd
        self.entrypoint = entrypoint
        self.workingDir = workingDir
        self.privileged = privileged
    }
}

/// The steps of a create: the pull when the image is not on the machine, then the create itself.
public enum ContainerCreateStep: Equatable, Sendable {
    case pulling(PullProgress)
    case creating
    /// The last step: the new container's id.
    case created(id: String)
}

extension ContainersClient {
    /// The stream a create answers with when the backend has no create (the stream ends at once with `notBuiltYet`).
    public static func unbuiltCreate() -> AsyncThrowingStream<ContainerCreateStep, any Error> {
        AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) }
    }
}
