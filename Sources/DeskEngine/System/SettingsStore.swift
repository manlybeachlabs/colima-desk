// Adapted from colima-desktop (MIT), Copyright (c) 2026 Miro Hudak: SystemServices (UserDefaultsSettingsStore).
import DeskKit
import Foundation

/// The app's settings as JSON in a UserDefaults suite (`cx.castle.colima-desk`; a test suite per run).
/// `@unchecked Sendable`: UserDefaults is documented as thread safe but not annotated.
public final class SettingsStore: @unchecked Sendable {
    public static let suiteName = "cx.castle.colima-desk"
    static let key = "settings.v1"
    /// The person's choice for docker commands (T7), apart from the settings JSON: a settings save from a page that read the settings
    /// earlier never drops it.
    static let dockerChoiceKey = "dockerChoice.v1"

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

    public func dockerChoice() -> String? {
        defaults.string(forKey: Self.dockerChoiceKey).flatMap { $0.isEmpty ? nil : $0 }
    }

    public func setDockerChoice(_ name: String?) {
        if let name, !name.isEmpty { defaults.set(name, forKey: Self.dockerChoiceKey) } else { defaults.removeObject(forKey: Self.dockerChoiceKey) }
    }

    /// Removes everything of a suite (tests).
    public static func erase(suiteName: String) {
        UserDefaults(suiteName: suiteName)?.removePersistentDomain(forName: suiteName)
    }
}
