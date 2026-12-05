import DeskKit
import Foundation

extension SettingsClient {
    /// The live SettingsClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        SettingsClient(
            load: { throw DeskError.notBuiltYet },
            save: { _ in throw DeskError.notBuiltYet },
            launchAtLogin: { throw DeskError.notBuiltYet },
            setLaunchAtLogin: { _ in throw DeskError.notBuiltYet }
        )
    }
}
