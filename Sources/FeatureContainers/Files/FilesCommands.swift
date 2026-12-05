import DeskKit

/// Menu commands of the Files tab.
public enum FilesCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "containers-files-up", title: "Enclosing Folder", menu: .container, key: "[", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "containers-files-copy-path", title: "Copy File Path", menu: .container, key: "c", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "containers-files-download", title: "Download File", menu: .container, key: "d", modifiers: ["command", "option"]),
    ]
}
