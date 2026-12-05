import DeskKit

/// The menu commands the Commands page adds.
public enum CommandsCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "commands.copyDockerContext", title: "Copy Docker Context Command", menu: .machine, key: "d", modifiers: ["command", "option", "shift"]),
    ]
}
