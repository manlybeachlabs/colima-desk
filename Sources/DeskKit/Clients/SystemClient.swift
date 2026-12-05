import Dependencies
import DependenciesMacros
import Foundation

/// The host: where colima is, how big the Mac is.
/// `liveValue` is set by the app root from DeskBackend (`SystemClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct SystemClient: Sendable {
    /// Path of the colima executable; nil when Colima is not installed.
    public var colimaPath: @Sendable () async throws -> String?
    /// CPU count, memory and free disk of the host (limits for the machine sheet).
    public var hostResources: @Sendable () async throws -> HostResources
}

extension SystemClient: TestDependencyKey {
    public static let testValue = SystemClient()
    public static var previewValue: SystemClient { PreviewWorld.value(SystemClient.self) ?? SystemClient() }
}

extension DependencyValues {
    public var systemClient: SystemClient {
        get { self[SystemClient.self] }
        set { self[SystemClient.self] = newValue }
    }
}
