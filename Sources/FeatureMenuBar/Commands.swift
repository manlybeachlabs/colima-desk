import DeskKit

/// The menu commands of the menu bar launcher: Open Colima Desk (⌘O) in the app's File menu.
public enum MenuBarCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "menubar-open", title: "Open Colima Desk", menu: .file, key: "o"),
    ]
}
