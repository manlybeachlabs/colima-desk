import DeskEngine
import DeskKit
import Foundation

/// The DockerPort of one machine's socket, composed of the per-area adapters of DeskEngine (each `init(engine:)`): containers, logs,
/// events and exec (DockerContainers), stats and files (DockerStats, DockerArchive), images (DockerImages), volumes and networks
/// (DockerVolumes, DockerNetworks). An area whose adapter has not merged yet answers `notBuiltYet`; when it lands, its lines here
/// forward to it.
public struct LiveDockerPort: DockerPort {
    public let engine: DockerEngine
    let containerAdapter: DockerContainers
    let statsAdapter: DockerStatsAdapter
    let archiveAdapter: DockerArchiveAdapter
    let imageAdapter: DockerImages
    let volumeAdapter: DockerVolumes
    let networkAdapter: DockerNetworks

    public init(engine: DockerEngine) {
        self.engine = engine
        containerAdapter = DockerContainers(engine: engine)
        statsAdapter = DockerStatsAdapter(engine: engine)
        archiveAdapter = DockerArchiveAdapter(engine: engine)
        imageAdapter = DockerImages(engine: engine)
        volumeAdapter = DockerVolumes(engine: engine)
        networkAdapter = DockerNetworks(engine: engine)
    }

    public init(socketPath: String) {
        self.init(engine: DockerEngine(socketPath: socketPath))
    }

    private static func pending<T>() throws -> T { throw DeskError.notBuiltYet }
    private static func pendingStream<T>() -> AsyncThrowingStream<T, any Error> {
        AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) }
    }

    // Containers, logs, events, exec: DockerContainers (ENG-T3). Engine facts and disk use: EngineFacts.swift.
    /// The containers of the machine without Colima Desk's own helpers (a volume's Files tab and import, an image's Terminal and Files
    /// tabs: label `VolumeHelper.label`): every list, count, Compose group and the menu bar read through here.
    public func containers() async throws -> [Container] {
        try await containerAdapter.containers().filter { $0.labels[VolumeHelper.label] == nil }
    }
    public func inspect(_ id: String) async throws -> ContainerDetails { try await containerAdapter.inspect(id) }
    public func kill(_ id: String, signal: String?) async throws { try await containerAdapter.kill(id, signal: signal) }
    public func perform(_ action: ContainerAction, on id: String) async throws { try await containerAdapter.perform(action, on: id) }
    public func remove(_ id: String, force: Bool) async throws { try await containerAdapter.remove(id, force: force) }
    public func logs(_ id: String, options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> { containerAdapter.logs(id, options: options) }
    public func events() -> AsyncThrowingStream<ContainerEvent, any Error> { containerAdapter.events() }
    public func exec(_ id: String, command: [String], size: TerminalSize) async throws -> any TerminalSession {
        try await containerAdapter.exec(id, command: command, size: size)
    }

    public func createContainer(_ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error> { containerAdapter.create(spec) }
    public func exposedPorts(_ image: String) async throws -> [ContainerCreateSpec.PortMapping] { try await containerAdapter.exposedPorts(image) }

    // Stats and files: DockerStats, DockerArchive (ENG-T4a).
    public func stats(_ id: String) -> AsyncThrowingStream<ContainerStats, any Error> { statsAdapter.stats(id) }
    public func listDirectory(_ id: String, path: String) async throws -> [FileEntry] { try await archiveAdapter.listDirectory(id, path: path) }
    public func listing(_ id: String, path: String) async throws -> FileListing { try await archiveAdapter.listing(id, path: path) }
    public func readFile(_ id: String, path: String, maxBytes: Int) async throws -> Data {
        try await archiveAdapter.readFile(id, path: path, maxBytes: maxBytes)
    }

    // Images: DockerImages (ENG-T4b).
    public func images() async throws -> [ContainerImage] { try await imageAdapter.list() }
    public func pull(_ reference: String) -> AsyncThrowingStream<PullProgress, any Error> { imageAdapter.pull(reference) }
    public func removeImage(_ id: String, force: Bool) async throws { try await imageAdapter.remove(id, force: force) }
    public func pruneImages(all: Bool) async throws -> PruneResult { try await imageAdapter.prune(all: all) }
    public func loadImage(from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> { imageAdapter.load(from: file) }
    public func importVolume(_ name: String, from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> { volumeAdapter.importVolume(name, from: file) }
    public func startScratch(image: String) async throws -> String { try await ImageScratch(engine: engine).start(image) }
    public func removeScratch(_ id: String) async { await ImageScratch(engine: engine).remove(id) }
    public func createScratch(image: String) async throws -> String { try await ImageScratch(engine: engine).create(image) }
    public func createVolumeHelper(_ volume: String) async throws -> String { try await VolumeHelper(engine: engine).create(volume) }

    // Volumes and networks: DockerVolumes, DockerNetworks (ENG-T4c).
    public func volumes() async throws -> [Volume] { try await volumeAdapter.volumes() }
    public func createVolume(_ name: String) async throws -> Volume { try await volumeAdapter.createVolume(name) }
    public func removeVolume(_ name: String, force: Bool) async throws { try await volumeAdapter.removeVolume(name, force: force) }
    public func pruneVolumes() async throws -> PruneResult { try await volumeAdapter.pruneVolumes() }
    public func networks() async throws -> [Network] { try await networkAdapter.networks() }
    public func createNetwork(_ name: String, driver: String) async throws -> Network { try await networkAdapter.createNetwork(name, driver: driver) }
    public func createNetwork(_ spec: NetworkCreateSpec) async throws -> Network { try await networkAdapter.createNetwork(spec) }
    public func removeNetwork(_ id: String) async throws { try await networkAdapter.removeNetwork(id) }
    public func pruneNetworks() async throws -> PruneResult { try await networkAdapter.pruneNetworks() }
}
