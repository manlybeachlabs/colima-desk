import Dependencies
import DependenciesMacros
import Foundation

/// Images of one machine: list, pull with progress, remove, prune; Docker Hub search and tags.
/// `liveValue` is set by the app root from DeskBackend (`ImagesClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ImagesClient: Sendable {
    public var list: @Sendable (_ machine: String) async throws -> [ContainerImage]
    /// Pulls a reference (e.g. `nginx:latest`) and streams the progress; finishes when the pull is done.
    public var pull: @Sendable (_ machine: String, _ reference: String) -> AsyncThrowingStream<PullProgress, any Error> = { _, _ in .finished() }
    public var remove: @Sendable (_ machine: String, _ id: String, _ force: Bool) async throws -> Void
    /// Removes dangling images (`all`: every unused image).
    public var prune: @Sendable (_ machine: String, _ all: Bool) async throws -> PruneResult
    /// Docker Hub repositories matching a term, best first (needs no running machine).
    public var search: @Sendable (_ term: String, _ limit: Int) async throws -> [HubImage] = { _, _ in [] }
    /// Import: loads the images of a `docker save` archive; streams the bytes sent, the last event names the loaded images.
    public var load: @Sendable (_ machine: String, _ file: URL) -> AsyncThrowingStream<UploadProgress, any Error> = { _, _ in .finished() }
    /// The Terminal tab of an image (parity I4): starts a temporary container of the image running a shell; its id.
    public var startScratch: @Sendable (_ machine: String, _ reference: String) async throws -> String = { _, _ in throw DeskError.notBuiltYet }
    /// The Files tab of an image (parity I4): a container of the image, created and never started; its id (`removeScratch` after).
    public var createScratch: @Sendable (_ machine: String, _ reference: String) async throws -> String = { _, _ in throw DeskError.notBuiltYet }
    /// Removes the temporary container when the tab closes.
    public var removeScratch: @Sendable (_ machine: String, _ id: String) async -> Void = { _, _ in }
    /// Recent tags of a Docker Hub repository (`nginx`, `grafana/grafana`), newest first; empty for another registry.
    public var tags: @Sendable (_ repository: String) async throws -> [HubTag] = { _ in [] }
}

extension ImagesClient: TestDependencyKey {
    public static let testValue = ImagesClient()
    public static var previewValue: ImagesClient { PreviewWorld.value(ImagesClient.self) ?? ImagesClient() }
}

extension DependencyValues {
    public var imagesClient: ImagesClient {
        get { self[ImagesClient.self] }
        set { self[ImagesClient.self] = newValue }
    }
}
