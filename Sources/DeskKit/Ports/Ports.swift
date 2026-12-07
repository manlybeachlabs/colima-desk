import Foundation

// The adapter ports DeskBackend builds the live clients on. DeskEngine implements them (Colima CLI, Docker Engine API over the
// profile's socket, kubectl, the host). Plain Swift protocols, async, no TCA. Every error thrown is a DeskError.

/// Progress lines of a long command (Colima's `INFO[...]` lines on stderr, pull status).
public typealias ProgressLine = @Sendable (String) -> Void

/// The `colima` CLI (one executable; COLIMA_HOME chooses the state folder).
public protocol ColimaPort: Sendable {
    /// `colima list --json`.
    func list() async throws -> [Machine]
    /// `colima status --json -p <name>`.
    func status(_ name: String) async throws -> Machine
    /// The machine's configuration (`colima.yaml` of the profile).
    func config(_ name: String) async throws -> MachineConfig
    /// `colima start -p <name>` for an existing machine; `activate` is true only for the machine the person chose for docker commands
    /// (Colima then switches docker, and kubectl with Kubernetes, to it: T7).
    func start(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws
    /// `colima start` with every field of the config as a flag (create, and edit of a changed config).
    func start(config: MachineConfig, progress: @escaping ProgressLine) async throws
    /// `colima stop [--force] -p <name>`.
    func stop(_ name: String, force: Bool, progress: @escaping ProgressLine) async throws
    /// `colima restart -p <name>`.
    func restart(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws
    /// `colima delete --force [--data] -p <name>`.
    func delete(_ name: String, withData: Bool, progress: @escaping ProgressLine) async throws
    /// Usage probe over `colima ssh`.
    func usage(_ name: String) async throws -> VMUsage
    /// `colima version`, e.g. `0.10.3`.
    func version() async throws -> String
    /// An interactive `colima ssh -p <name>` in a pseudo terminal.
    func shell(_ name: String, size: TerminalSize) async throws -> any TerminalSession
}

/// The Docker Engine API of one engine (one unix socket).
public protocol DockerPort: Sendable {
    func info() async throws -> EngineInfo
    func diskUsage() async throws -> DiskUsage
    func containers() async throws -> [Container]
    func inspect(_ id: String) async throws -> ContainerDetails
    func perform(_ action: ContainerAction, on id: String) async throws
    /// Sends `signal` (a name like SIGTERM or a number; nil means SIGKILL) to the container.
    func kill(_ id: String, signal: String?) async throws
    func remove(_ id: String, force: Bool) async throws
    func logs(_ id: String, options: LogOptions) -> AsyncThrowingStream<LogLine, any Error>
    func events() -> AsyncThrowingStream<ContainerEvent, any Error>
    func exec(_ id: String, command: [String], size: TerminalSize) async throws -> any TerminalSession
    func stats(_ id: String) -> AsyncThrowingStream<ContainerStats, any Error>
    func listDirectory(_ id: String, path: String) async throws -> [FileEntry]
    /// Like `listDirectory`, and says when the scan stopped early.
    func listing(_ id: String, path: String) async throws -> FileListing
    func readFile(_ id: String, path: String, maxBytes: Int) async throws -> Data
    func images() async throws -> [ContainerImage]
    func pull(_ reference: String) -> AsyncThrowingStream<PullProgress, any Error>
    func removeImage(_ id: String, force: Bool) async throws
    func pruneImages(all: Bool) async throws -> PruneResult
    func volumes() async throws -> [Volume]
    func createVolume(_ name: String) async throws -> Volume
    func removeVolume(_ name: String, force: Bool) async throws
    func pruneVolumes() async throws -> PruneResult
    func networks() async throws -> [Network]
    func createNetwork(_ name: String, driver: String) async throws -> Network
    /// New Network with its Advanced fields: `EnableIPv6` and `IPAM.Config[0].Subnet`.
    func createNetwork(_ spec: NetworkCreateSpec) async throws -> Network
    /// New Container: pulls the image when missing (with the spec's platform), then `POST /containers/create?name=&platform=`.
    func createContainer(_ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error>
    /// The image's `ExposedPorts` as same-number mappings; empty when the image is not on the machine.
    func exposedPorts(_ image: String) async throws -> [ContainerCreateSpec.PortMapping]
    func removeNetwork(_ id: String) async throws
    func pruneNetworks() async throws -> PruneResult
    /// Import on the Images page: `POST /images/load` with the file as the body; the last event names the loaded images.
    func loadImage(from file: URL) -> AsyncThrowingStream<UploadProgress, any Error>
    /// Import from File… on the New Volume sheet: creates the volume, puts the archive's files into it through a helper container
    /// (`PUT /containers/{id}/archive`), removes the helper; the last event names the volume.
    func importVolume(_ name: String, from file: URL) -> AsyncThrowingStream<UploadProgress, any Error>
    /// The image's Terminal tab: a temporary container of the image running a shell; its id.
    func startScratch(image: String) async throws -> String
    /// Removes a temporary container (`startScratch`, `createScratch`, `createVolumeHelper`).
    func removeScratch(_ id: String) async
    /// The image's Files tab: a container of the image, created and never started; its id.
    func createScratch(image: String) async throws -> String
    /// The volume's Files tab: a helper container (created, never started) with the volume at /volume; its id.
    func createVolumeHelper(_ volume: String) async throws -> String
}

extension DockerPort {
    public func loadImage(from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> { AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) } }
    public func importVolume(_ name: String, from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> { AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) } }
    public func startScratch(image: String) async throws -> String { throw DeskError.notBuiltYet }
    public func removeScratch(_ id: String) async {}
    public func createScratch(image: String) async throws -> String { throw DeskError.notBuiltYet }
    public func createVolumeHelper(_ volume: String) async throws -> String { throw DeskError.notBuiltYet }
}

/// kubectl on one context (Colima's context of a machine: `colima` or `colima-<name>`).
public protocol KubePort: Sendable {
    func namespaces(context: String) async throws -> [String]
    func pods(context: String, namespace: String?) async throws -> [Pod]
    func services(context: String, namespace: String?) async throws -> [KubeService]
    func logs(context: String, namespace: String, pod: String, container: String?) -> AsyncThrowingStream<LogLine, any Error>
    func delete(context: String, kind: KubeObjectKind, namespace: String, name: String) async throws
    /// Starts `kubectl port-forward`; it runs until `stopPortForward`.
    func portForward(context: String, namespace: String, service: String, remotePort: Int, localPort: Int?) async throws -> PortForward
    func stopPortForward(_ id: String) async throws
    /// The last `tail` lines (nil: the whole log) of the pod, or of its previous container when `previous`; follows until cancelled.
    func logs(context: String, namespace: String, pod: String, container: String?, tail: Int?, previous: Bool) -> AsyncThrowingStream<LogLine, any Error>
    /// The forwards that still run (one that died is not listed).
    func portForwards() async -> [PortForward]
    /// Why a forward ended on its own (kubectl's last words); nil when it runs, was stopped, or is unknown.
    func portForwardFailure(_ id: String) async -> String?
    /// Stops every forward (the app quitting).
    func stopAllPortForwards() async
    /// A shell in the pod with a TTY (`kubectl exec -it`).
    func exec(context: String, namespace: String, pod: String, container: String?, size: TerminalSize) async throws -> any TerminalSession
    /// The pod's figures (`kubectl top pod`).
    func top(context: String, namespace: String, pod: String) async throws -> PodMetrics
}

extension KubePort {
    public func logs(context: String, namespace: String, pod: String, container: String?, tail: Int?, previous: Bool) -> AsyncThrowingStream<LogLine, any Error> {
        logs(context: context, namespace: namespace, pod: pod, container: container)
    }
    public func portForwards() async -> [PortForward] { [] }
    public func portForwardFailure(_ id: String) async -> String? { nil }
    public func stopAllPortForwards() async {}
    public func exec(context: String, namespace: String, pod: String, container: String?, size: TerminalSize) async throws -> any TerminalSession { throw DeskError.notBuiltYet }
    public func top(context: String, namespace: String, pod: String) async throws -> PodMetrics { .noMetricsServer }
}

/// The host: executables, resources, contexts, settings storage, launch at login.
public protocol SystemPort: Sendable {
    /// The colima executable (settings path, PATH, Homebrew's folders); nil when not installed.
    func colimaPath() async -> String?
    func hostResources() async throws -> HostResources
    func dockerContexts() async throws -> [DeskContext]
    func useDockerContext(_ name: String) async throws
    func kubeContexts() async throws -> [DeskContext]
    func useKubeContext(_ name: String) async throws
    func loadSettings() async throws -> DeskSettings
    func saveSettings(_ settings: DeskSettings) async throws
    func launchAtLogin() async throws -> Bool
    func setLaunchAtLogin(_ on: Bool) async throws
    /// The person's choice for docker commands (a context name), kept apart from the settings so a settings save never drops it (T7).
    func dockerChoice() async -> String?
    func setDockerChoice(_ name: String?) async
    /// Writes a Colima machine's Docker context back (name, endpoint `unix://<COLIMA_HOME>/<profile>/docker.sock`, Colima's description)
    /// and makes it current (T7: Colima's stop removed it).
    func restoreColimaContext(_ profile: String) async throws
}

extension SystemPort {
    public func dockerChoice() async -> String? { nil }
    public func setDockerChoice(_ name: String?) async {}
    public func restoreColimaContext(_ profile: String) async throws {}
}

extension DockerPort {
    public func createNetwork(_ spec: NetworkCreateSpec) async throws -> Network {
        guard spec.isPlain else { throw DeskError.notBuiltYet }
        return try await createNetwork(spec.name, driver: spec.driver)
    }
    public func createContainer(_ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error> {
        AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) }
    }
    public func exposedPorts(_ image: String) async throws -> [ContainerCreateSpec.PortMapping] { [] }
    public func listing(_ id: String, path: String) async throws -> FileListing { FileListing(entries: try await listDirectory(id, path: path)) }
}
