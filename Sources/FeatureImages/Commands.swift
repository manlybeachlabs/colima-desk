import DeskKit

/// The menu commands the Images page adds; the app root forwards a chosen command to `ImagesFeature.Action.menuCommand`.
/// One key map on the three resource pages: ⌘N New (Pull Image here), ⌘R Refresh, ⌘⌫ Delete selected, ⌘⇧K Prune, Escape closes the panel.
/// Delete keeps its key on the page's own guarded button (off while the Search field has the keyboard); the menu item has none.
public enum ImagesCommands {
    public static let pull = "images.pull"
    public static let importImage = "images.import"
    public static let prune = "images.prune"
    public static let delete = "images.delete"
    public static let refresh = "images.refresh"
    public static let search = "images.search"

    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: pull, title: "Pull Image…", menu: .file, key: "n", modifiers: ["command"]),
        DeskMenuCommand(id: importImage, title: "Import Image…", menu: .file, key: "i", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: prune, title: "Prune Unused Images…", menu: .file, key: "k", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: delete, title: "Delete Image", menu: .edit),
        DeskMenuCommand(id: refresh, title: "Refresh Images", menu: .view, key: "r", modifiers: ["command"]),
        DeskMenuCommand(id: search, title: "Search Images", menu: .edit, key: "f", modifiers: ["command"]),
    ]
}
