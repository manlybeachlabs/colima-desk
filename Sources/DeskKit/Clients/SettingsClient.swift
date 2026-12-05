import Dependencies
import DependenciesMacros
import Foundation

/// The app's settings and launch at login.
/// `liveValue` is set by the app root from DeskBackend (`SettingsClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct SettingsClient: Sendable {
    public var load: @Sendable () async throws -> DeskSettings
    public var save: @Sendable (_ settings: DeskSettings) async throws -> Void
    public var launchAtLogin: @Sendable () async throws -> Bool
    public var setLaunchAtLogin: @Sendable (_ on: Bool) async throws -> Void
}

extension SettingsClient: TestDependencyKey {
    public static let testValue = SettingsClient()
    public static var previewValue: SettingsClient { PreviewWorld.value(SettingsClient.self) ?? SettingsClient() }
}

extension DependencyValues {
    public var settingsClient: SettingsClient {
        get { self[SettingsClient.self] }
        set { self[SettingsClient.self] = newValue }
    }
}
