import DeskKit

/// The menu commands the Settings window adds: one per pane (Command-Option-1 to 4, active while the Settings page shows; Command-1 to 4 are the shell's pages).
public enum SettingsCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "settings.pane.general", title: "Settings: General", menu: .view, key: "1", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "settings.pane.colima", title: "Settings: Colima", menu: .view, key: "2", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "settings.pane.docker", title: "Settings: Docker", menu: .view, key: "3", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "settings.pane.about", title: "Settings: About", menu: .view, key: "4", modifiers: ["command", "option"]),
    ]

    /// The pane a command id opens, nil for any other id.
    public static func pane(forCommand id: String) -> SettingsFeature.State.Pane? {
        SettingsFeature.State.Pane(rawValue: String(id.dropFirst("settings.pane.".count))).flatMap { id.hasPrefix("settings.pane.") ? $0 : nil }
    }
}
