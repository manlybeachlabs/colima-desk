import DeskKit

/// The menu commands the Volumes page adds; the app root forwards a chosen command to the page's actions.
/// One key map on the three resource pages: ⌘N New, ⌘R Refresh, ⌘⌫ Delete selected, ⌘⇧K Prune, Escape closes the panel.
/// Escape lives on the page's own button: the root dispatches only the commands listed here (Refresh is one of them, in the View menu).
/// Delete keeps its key on the page's own guarded button (off while the Search field has the keyboard); the menu item has none.
public enum VolumesCommands {
    public static let new = "volumes.new"
    public static let prune = "volumes.prune"
    public static let copyMountpoint = "volumes.copy-mountpoint"
    public static let delete = "volumes.delete"
    public static let refresh = "volumes.refresh"

    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: new, title: "New Volume", menu: .file, key: "n", modifiers: ["command"]),
        DeskMenuCommand(id: prune, title: "Prune Unused Volumes…", menu: .file, key: "k", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: copyMountpoint, title: "Copy Volume Mountpoint", menu: .edit, key: "c", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: delete, title: "Delete Volume", menu: .edit),
        DeskMenuCommand(id: refresh, title: "Refresh Volumes", menu: .view, key: "r", modifiers: ["command"]),
    ]
}
