import DeskKit

/// Menu commands of the Logs tab; the same keys sit on the tab's buttons (`logs-search`, `logs-next`, `logs-previous`, `logs-save`, `logs-clear`).
public enum LogsCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "logs-find", title: "Find in Logs", menu: .container, key: "f"),
        DeskMenuCommand(id: "logs-next", title: "Next Match", menu: .container, key: "g"),
        DeskMenuCommand(id: "logs-previous", title: "Previous Match", menu: .container, key: "g", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "logs-save", title: "Save Logs…", menu: .container, key: "s"),
        DeskMenuCommand(id: "logs-clear", title: "Clear Logs", menu: .container, key: "k"),
    ]
}
