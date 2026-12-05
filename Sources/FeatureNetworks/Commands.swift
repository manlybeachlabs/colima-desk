import DeskKit

/// The menu commands the Networks page adds. The ids are what the shell routes to the page's actions.
public enum NetworksCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "networks.new", title: "New Network", menu: .file, key: "n", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "networks.prune", title: "Prune Networks", menu: .file, key: "p", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "networks.refresh", title: "Refresh Networks", menu: .view, key: "r", modifiers: ["command", "option"]),
    ]
}
