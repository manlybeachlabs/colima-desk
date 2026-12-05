import DeskKit

/// The menu commands the Images page adds. The page also binds the same keys on its own buttons.
public enum ImagesCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "images.pull", title: "Pull Image…", menu: .file, key: "p", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "images.prune", title: "Prune Unused Images…", menu: .file, key: "k", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "images.delete", title: "Delete Image", menu: .edit, key: "\u{8}", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "images.refresh", title: "Refresh Images", menu: .view, key: "r", modifiers: ["command"]),
        DeskMenuCommand(id: "images.search", title: "Search Images", menu: .edit, key: "f", modifiers: ["command"]),
    ]
}
