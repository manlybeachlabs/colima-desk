import DeskKit

/// The menu commands the Activity Monitor page adds (the shell sends the matching action to the page when it is shown).
public enum MonitorCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "monitor.pause", title: "Pause or Resume Live Refresh", menu: .view, key: "p", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "monitor.refresh", title: "Refresh Activity Monitor", menu: .view, key: "r", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "monitor.open", title: "Open Selected Row", menu: .view, key: "o", modifiers: ["command", "option"]),
    ]
}
