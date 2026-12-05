import DeskKit

/// The menu commands the Volumes page adds; the page's buttons carry the same key equivalents.
public enum VolumesCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "volumes.new", title: "New Volume", menu: .file, key: "n", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "volumes.prune", title: "Remove Unused Volumes", menu: .file, key: "k", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "volumes.copy-mountpoint", title: "Copy Volume Mountpoint", menu: .edit, key: "c", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "volumes.delete", title: "Delete Volume", menu: .edit, key: "\u{8}", modifiers: ["command"]),
    ]
}
