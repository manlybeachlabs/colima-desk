import Dependencies
import DependenciesMacros
import Foundation

/// Running backend operations with progress (start, stop, create, delete, pull).
/// `liveValue` is set by the app root from DeskBackend (`OperationsClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct OperationsClient: Sendable {
    /// The current list of operations (running and recently finished) every time it changes, until cancelled.
    public var updates: @Sendable () -> AsyncStream<[DeskOperation]> = { .finished }
    /// The list now.
    public var current: @Sendable () async -> [DeskOperation] = { [] }
    public var cancel: @Sendable (_ id: UUID) async throws -> Void
}

extension OperationsClient: TestDependencyKey {
    public static let testValue = OperationsClient()
    public static var previewValue: OperationsClient { PreviewWorld.value(OperationsClient.self) ?? OperationsClient() }
}

extension DependencyValues {
    public var operationsClient: OperationsClient {
        get { self[OperationsClient.self] }
        set { self[OperationsClient.self] = newValue }
    }
}
