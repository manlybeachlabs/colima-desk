import Dependencies
import DependenciesMacros
import Foundation

/// Files inside a container (Files tab): list a folder, read a file.
/// `liveValue` is set by the app root from DeskBackend (`ArchiveClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ArchiveClient: Sendable {
    public var list: @Sendable (_ machine: String, _ id: String, _ path: String) async throws -> [FileEntry]
    /// Like `list`, and says when the scan stopped early (a folder with a huge tree below it).
    public var listing: @Sendable (_ machine: String, _ id: String, _ path: String) async throws -> FileListing
    /// Reads at most `maxBytes` of a file.
    public var read: @Sendable (_ machine: String, _ id: String, _ path: String, _ maxBytes: Int) async throws -> Data
}

extension ArchiveClient: TestDependencyKey {
    public static let testValue = ArchiveClient()
    public static var previewValue: ArchiveClient { PreviewWorld.value(ArchiveClient.self) ?? ArchiveClient() }
}

extension DependencyValues {
    public var archiveClient: ArchiveClient {
        get { self[ArchiveClient.self] }
        set { self[ArchiveClient.self] = newValue }
    }
}
