import DeskKit

/// The menu commands the terminal adds (the Containers Terminal tab and the Machines Shell route them to the focused `TerminalModel`).
public enum TerminalCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "terminal.bigger", title: "Bigger Terminal Text", menu: .view, key: "+", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "terminal.smaller", title: "Smaller Terminal Text", menu: .view, key: "-", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "terminal.actual-size", title: "Actual Terminal Text Size", menu: .view, key: "0", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "terminal.clear", title: "Clear Terminal", menu: .view, key: "k", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "terminal.reconnect", title: "Reconnect Terminal", menu: .view, key: "r", modifiers: ["command", "shift"]),
    ]
}
