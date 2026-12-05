import DeskKit

/// The menu commands the Networks page adds. The app root forwards a chosen command to the page's actions (`NetworksFeature.Action.menuCommand`).
/// One key map on the three resource pages: ⌘N New, ⌘R Refresh, ⌘⌫ Delete selected, ⌘⇧K Prune, Escape closes the panel.
/// Delete and Escape live on the page's own buttons (Delete is off while the Search field has the keyboard).
public enum NetworksCommands {
    public static let new = "networks.new"
    public static let prune = "networks.prune"
    public static let refresh = "networks.refresh"

    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: new, title: "New Network", menu: .file, key: "n", modifiers: ["command"]),
        DeskMenuCommand(id: prune, title: "Prune Unused Networks…", menu: .file, key: "k", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: refresh, title: "Refresh Networks", menu: .view, key: "r", modifiers: ["command"]),
    ]
}
