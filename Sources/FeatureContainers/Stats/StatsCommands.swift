import DeskKit

/// Menu commands of the Stats tab.
public enum StatsCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "containers-stats-pause", title: "Pause or Resume Stats", menu: .container, key: "p", modifiers: ["command", "option"]),
    ]
}
