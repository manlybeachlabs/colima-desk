import DeskEngine
import DeskKit
import Foundation

/// The DockerPort of one machine's socket, composed of the per-area adapters of DeskEngine (each `init(engine:)`): containers, logs,
/// events and exec (DockerContainers), stats and files (DockerStats, DockerArchive), images (DockerImages), volumes and networks
/// (DockerVolumes, DockerNetworks). An area whose adapter has not merged yet answers `notBuiltYet`; when it lands, its lines here
/// forward to it.
public struct LiveDockerPort: DockerPort {
    public let engine: DockerEngine
    let imageAdapter: DockerImages

    public init(engine: DockerEngine) {
        self.engine = engine
        imageAdapter = DockerImages(engine: engine)
    }

    public init(socketPath: String) {
        self.init(engine: DockerEngine(socketPath: socketPath))
    }

    private static func pending<T>() throws -> T { throw DeskError.notBuiltYet }
    private static func pendingStream<T>() -> AsyncThrowingStream<T, any Error> {
        AsyncThrowingStream { $0.finish(throwing: DeskError.notBuiltYet) }
    }

    // Engine facts and containers: DockerContainers (ENG-T3).
    public func info() async throws -> EngineInfo { try Self.pending() }
    public func diskUsage() async throws -> DiskUsage { try Self.pending() }
    public func containers() async throws -> [Container] { try Self.pending() }
    public func inspect(_ id: String) async throws -> ContainerDetails { try Self.pending() }
    public func perform(_ action: ContainerAction, on id: String) async throws { try Self.pending() as Void }
    public func remove(_ id: String, force: Bool) async throws { try Self.pending() as Void }
    public func logs(_ id: String, options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> { Self.pendingStream() }
    public func events() -> AsyncThrowingStream<ContainerEvent, any Error> { Self.pendingStream() }
    public func exec(_ id: String, command: [String], size: TerminalSize) async throws -> any TerminalSession { throw DeskError.notBuiltYet }

    // Stats and files: DockerStats, DockerArchive (ENG-T4a).
    public func stats(_ id: String) -> AsyncThrowingStream<ContainerStats, any Error> { Self.pendingStream() }
    public func listDirectory(_ id: String, path: String) async throws -> [FileEntry] { try Self.pending() }
    public func readFile(_ id: String, path: String, maxBytes: Int) async throws -> Data { try Self.pending() }

    // Images: DockerImages (ENG-T4b).
    public func images() async throws -> [ContainerImage] { try await imageAdapter.list() }
    public func pull(_ reference: String) -> AsyncThrowingStream<PullProgress, any Error> { imageAdapter.pull(reference) }
    public func removeImage(_ id: String, force: Bool) async throws { try await imageAdapter.remove(id, force: force) }
    public func pruneImages(all: Bool) async throws -> PruneResult { try await imageAdapter.prune(all: all) }

    // Volumes and networks: DockerVolumes, DockerNetworks (ENG-T4c).
    public func volumes() async throws -> [Volume] { try Self.pending() }
    public func createVolume(_ name: String) async throws -> Volume { try Self.pending() }
    public func removeVolume(_ name: String, force: Bool) async throws { try Self.pending() as Void }
    public func pruneVolumes() async throws -> PruneResult { try Self.pending() }
    public func networks() async throws -> [Network] { try Self.pending() }
    public func createNetwork(_ name: String, driver: String) async throws -> Network { try Self.pending() }
    public func removeNetwork(_ id: String) async throws { try Self.pending() as Void }
    public func pruneNetworks() async throws -> PruneResult { try Self.pending() }
}
