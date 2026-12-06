import DeskFiles
import DeskKit

/// The menu commands the Containers page adds (the Container menu). The app root turns them into SwiftUI commands and forwards
/// a chosen one as `ContainersFeature.Action.menuCommand(id)`. The page also binds Command-F and Command-Delete itself while it shows.
public enum ContainersCommands {
    public static let find = "containers-find"
    public static let refresh = "containers-refresh"
    public static let start = "containers-start"
    public static let stop = "containers-stop"
    public static let restart = "containers-restart"
    public static let pause = "containers-pause"
    public static let unpause = "containers-unpause"
    public static let delete = "containers-delete"
    public static let newContainer = "containers-new"
    public static let selectAll = "containers-select-all"
    public static let deleteImmediately = "containers-delete-immediately"

    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: newContainer, title: "New Container…", menu: .file, key: "n"),
        DeskMenuCommand(id: find, title: "Find Container", menu: .edit, key: "f"),
        DeskMenuCommand(id: refresh, title: "Refresh Containers", menu: .view, key: "r"),
        DeskMenuCommand(id: start, title: "Start Container", menu: .container, key: "s", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: stop, title: "Stop Container", menu: .container, key: "x", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: restart, title: "Restart Container", menu: .container, key: "r", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: pause, title: "Pause Container", menu: .container, key: "p", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: unpause, title: "Resume Container", menu: .container, key: "u", modifiers: ["command", "shift"]),
        // Edit menu, as the reference: Select All (the page binds ⌘A itself while the search is not being typed in, so ⌘A still selects
        // the search's text there), Delete (asks once for every selected row, ⌘⌫) and Delete Immediately (⌥⌘⌫, no question).
        DeskMenuCommand(id: selectAll, title: "Select All Containers", menu: .edit),
        DeskMenuCommand(id: delete, title: "Delete Container…", menu: .edit, key: "\u{8}"),
        DeskMenuCommand(id: deleteImmediately, title: "Delete Container Immediately", menu: .edit, key: "\u{8}", modifiers: ["command", "option"]),
    ] + StatsCommands.commands + FilesCommands.commands
}
