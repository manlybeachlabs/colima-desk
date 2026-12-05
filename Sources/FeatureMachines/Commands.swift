import DeskKit

/// The menu commands the Machines page adds.
public enum MachinesCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "machines-new", title: "New Machine…", menu: .machine, key: "n", modifiers: ["command"]),
        DeskMenuCommand(id: "machines-start", title: "Start Machine", menu: .machine, key: "r", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "machines-stop", title: "Stop Machine", menu: .machine, key: ".", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "machines-restart", title: "Restart Machine", menu: .machine, key: "r", modifiers: ["command", "shift"]),
        DeskMenuCommand(id: "machines-delete", title: "Delete Machine…", menu: .machine, key: "\u{8}", modifiers: ["command"]),
        DeskMenuCommand(id: "machines-refresh", title: "Refresh Machines", menu: .machine, key: "r", modifiers: ["command"]),
    ]
}
