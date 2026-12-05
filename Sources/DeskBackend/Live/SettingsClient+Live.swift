import DeskKit
import Foundation

extension SettingsClient {
    /// The live SettingsClient over the host port; saving wakes the poller so a new refresh interval applies at once.
    public static func live(backend: Backend) -> Self {
        SettingsClient(
            load: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.loadSettings() }
            },
            save: { settings in
                let system = try await backend.systemPort()
                guard settings.refreshSeconds >= 1 else { throw DeskError(.invalidInput, "Refresh every 1 second or more") }
                try await deskErrors { try await system.saveSettings(settings) }
                await backend.setRefresh(seconds: settings.refreshSeconds)
            },
            launchAtLogin: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.launchAtLogin() }
            },
            setLaunchAtLogin: { on in
                let system = try await backend.systemPort()
                try await deskErrors { try await system.setLaunchAtLogin(on) }
            }
        )
    }
}
