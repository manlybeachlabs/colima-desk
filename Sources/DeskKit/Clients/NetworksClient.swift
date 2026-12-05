import Dependencies
import DependenciesMacros
import Foundation

/// Networks of one machine.
/// `liveValue` is set by the app root from DeskBackend (`NetworksClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct NetworksClient: Sendable {
    public var list: @Sendable (_ machine: String) async throws -> [Network]
    public var create: @Sendable (_ machine: String, _ name: String, _ driver: String) async throws -> Network
    public var remove: @Sendable (_ machine: String, _ id: String) async throws -> Void
    /// Removes unused networks.
    public var prune: @Sendable (_ machine: String) async throws -> PruneResult
}

extension NetworksClient: TestDependencyKey {
    public static let testValue = NetworksClient()
    public static var previewValue: NetworksClient { PreviewWorld.value(NetworksClient.self) ?? NetworksClient() }
}

extension DependencyValues {
    public var networksClient: NetworksClient {
        get { self[NetworksClient.self] }
        set { self[NetworksClient.self] = newValue }
    }
}
