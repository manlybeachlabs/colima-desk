// Adapted from colima-desktop (MIT), Copyright (c) 2026 Miro Hudak: SystemServices (UserDefaultsSettingsStore).
import DeskKit
import Foundation

/// The app's settings as JSON in a UserDefaults suite (`cx.castle.colima-desk`; a test suite per run).
/// `@unchecked Sendable`: UserDefaults is documented as thread safe but not annotated.
public final class SettingsStore: @unchecked Sendable {
    public static let suiteName = "cx.castle.colima-desk"
    static let key = "settings.v1"

    private let defaults: UserDefaults

    public init(suiteName: String = SettingsStore.suiteName) {
        defaults = UserDefaults(suiteName: suiteName) ?? .standard
    }

    /// Stored settings; the defaults when nothing is stored or the stored value cannot be read.
    public func load() -> DeskSettings {
        guard let data = defaults.data(forKey: Self.key), let settings = try? JSONDecoder().decode(DeskSettings.self, from: data) else {
            return DeskSettings()
        }
        return settings
    }

    public func save(_ settings: DeskSettings) throws {
        do { defaults.set(try JSONEncoder().encode(settings), forKey: Self.key) }
        catch { throw DeskError(.unknown, "Cannot save the settings") }
    }

    /// Removes everything of a suite (tests).
    public static func erase(suiteName: String) {
        UserDefaults(suiteName: suiteName)?.removePersistentDomain(forName: suiteName)
    }
}
