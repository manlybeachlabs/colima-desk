import Dependencies
import DependenciesMacros
import Foundation

/// File > Migrate from Docker Desktop… (D-042): finds Docker Desktop through its Docker context, reads what it has, and copies one item at a
/// time into a Colima machine. Docker Desktop is only read; nothing there is changed or deleted.
/// `liveValue` is set by the app root from DeskBackend (`MigrationClient.live(backend:)`); `previewValue` and `testValue` find no Docker Desktop
/// (the in-memory world has none); tests set what they need.
@DependencyClient
public struct MigrationClient: Sendable {
    /// Docker Desktop's context and whether its socket answers.
    public var find: @Sendable () async -> DockerDesktop.Status = { .notInstalled }
    /// What Docker Desktop has (images with their tags, volumes with sizes, containers with their settings).
    public var inventory: @Sendable (_ socket: String) async throws -> MigrationInventory
    /// The names the Colima machine has already.
    public var targetNames: @Sendable (_ machine: String) async throws -> MigrationTargetNames
    /// Copies one item from Docker Desktop's socket into the machine; streams the bytes moved so far. The stream ends when the item is on the machine.
    public var copy: @Sendable (_ socket: String, _ machine: String, _ item: MigrationItem) -> AsyncThrowingStream<MigrationProgress, any Error> = { _, _, _ in .finished() }
}

extension MigrationClient: TestDependencyKey {
    public static let testValue = MigrationClient()
    public static var previewValue: MigrationClient { PreviewWorld.value(MigrationClient.self) ?? MigrationClient() }
}

extension DependencyValues {
    public var migrationClient: MigrationClient {
        get { self[MigrationClient.self] }
        set { self[MigrationClient.self] = newValue }
    }
}
