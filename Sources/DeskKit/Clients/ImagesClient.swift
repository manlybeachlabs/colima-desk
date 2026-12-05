import Dependencies
import DependenciesMacros
import Foundation

/// Images of one machine: list, pull with progress, remove, prune.
/// `liveValue` is set by the app root from DeskBackend (`ImagesClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ImagesClient: Sendable {
    public var list: @Sendable (_ machine: String) async throws -> [ContainerImage]
    /// Pulls a reference (e.g. `nginx:latest`) and streams the progress; finishes when the pull is done.
    public var pull: @Sendable (_ machine: String, _ reference: String) -> AsyncThrowingStream<PullProgress, any Error> = { _, _ in .finished() }
    public var remove: @Sendable (_ machine: String, _ id: String, _ force: Bool) async throws -> Void
    /// Removes dangling images (`all`: every unused image).
    public var prune: @Sendable (_ machine: String, _ all: Bool) async throws -> PruneResult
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
