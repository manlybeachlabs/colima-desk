import Dependencies
import DependenciesMacros
import Foundation

/// Volumes of one machine.
/// `liveValue` is set by the app root from DeskBackend (`VolumesClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct VolumesClient: Sendable {
    public var list: @Sendable (_ machine: String) async throws -> [Volume]
    public var create: @Sendable (_ machine: String, _ name: String) async throws -> Volume
    public var remove: @Sendable (_ machine: String, _ name: String, _ force: Bool) async throws -> Void
    /// Removes unused volumes.
    public var prune: @Sendable (_ machine: String) async throws -> PruneResult
    /// Import from File…: a new volume (`name`; empty: Docker picks one) with the files of a .tar archive; streams the bytes sent, the last
    /// event names the volume. A failed import leaves no volume.
    public var importArchive: @Sendable (_ machine: String, _ name: String, _ file: URL) -> AsyncThrowingStream<UploadProgress, any Error> = { _, _, _ in .finished() }
}

extension VolumesClient: TestDependencyKey {
    public static let testValue = VolumesClient()
    public static var previewValue: VolumesClient { PreviewWorld.value(VolumesClient.self) ?? VolumesClient() }
}

extension DependencyValues {
    public var volumesClient: VolumesClient {
        get { self[VolumesClient.self] }
        set { self[VolumesClient.self] = newValue }
    }
}
