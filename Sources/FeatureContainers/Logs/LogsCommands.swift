import DeskKit

/// Menu commands of the Logs tab; the same keys sit on the tab's buttons (`logs-search`, `logs-next`, `logs-previous`, `logs-save`, `logs-clear`).
public enum LogsCommands {
    public static let wrap = "logs-wrap"
    public static let bigger = "logs-bigger"
    public static let smaller = "logs-smaller"
    public static let actualSize = "logs-actual-size"

    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "logs-find", title: "Find in Logs", menu: .container, key: "f"),
        DeskMenuCommand(id: "logs-next", title: "Next Match", menu: .container, key: "g"),
        DeskMenuCommand(id: "logs-previous", title: "Previous Match", menu: .container, key: "g", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "logs-save", title: "Save Logs…", menu: .container, key: "s"),
        DeskMenuCommand(id: "logs-clear", title: "Clear Logs", menu: .container, key: "k"),
        // View menu (the reference's Wrap Log Lines and Logs Font Size; words as the terminal's Bigger / Smaller / Actual Terminal Text).
        DeskMenuCommand(id: wrap, title: "Wrap Log Lines", menu: .view),
        DeskMenuCommand(id: bigger, title: "Bigger Log Text", menu: .view, key: "+"),
        DeskMenuCommand(id: smaller, title: "Smaller Log Text", menu: .view, key: "-"),
        DeskMenuCommand(id: actualSize, title: "Actual Log Text Size", menu: .view, key: "0"),
    ]
}
