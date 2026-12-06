import ComposableArchitecture
import DeskKit
import SwiftUI

/// The menu commands of the window: Command 1 to 9 show the sidebar rows in order, Command comma shows Settings, Control Command S folds the sidebar.
/// The app root adds `ShellMenuCommands` to its window scene; `commands` lists the same items for the shared command list.
public enum ShellCommands {
    public static let toggleSidebar = "shell-toggle-sidebar"

    /// The id of the command that shows a sidebar row.
    public static func goCommand(_ item: SidebarItem) -> String { "shell-go-\(item.rawValue)" }

    /// The row a `shell-go-<item>` command shows.
    public static func item(forCommand id: String) -> SidebarItem? {
        guard id.hasPrefix("shell-go-") else { return nil }
        return SidebarItem(rawValue: String(id.dropFirst("shell-go-".count)))
    }

    /// Toggle Sidebar is Control-Command-S, as in macOS and the reference app (spec shell-S04, M51): the menu item binds this same chord,
    /// so list and menu cannot differ.
    static let toggleSidebarShortcut: (key: KeyEquivalent, modifiers: EventModifiers) = ("s", [.command, .control])

    public static let commands: [DeskMenuCommand] =
        SidebarItem.allCases.map { DeskMenuCommand(id: goCommand($0), title: $0.title, menu: .view, key: $0.shortcutKey.isEmpty ? nil : $0.shortcutKey) }
        + [DeskMenuCommand(id: toggleSidebar, title: "Toggle Sidebar", menu: .view, key: "s", modifiers: ["command", "control"])]
}

/// The window's menu items over the shell's store: the page items (Command 1 to 9) in the View menu, Settings on Command comma
/// (it replaces the app menu's Settings item: Settings is a page of the window), and Toggle Sidebar.
public struct ShellMenuCommands: Commands {
    let store: StoreOf<ShellFeature>

    public init(store: StoreOf<ShellFeature>) { self.store = store }

    public var body: some Commands {
        CommandGroup(replacing: .appSettings) {
            Button("Settings…") { store.send(.menuCommand(ShellCommands.goCommand(.settings))) }
                .keyboardShortcut(",", modifiers: .command)
        }
        // The Help menu (parity B4): the project's items only when the build names its home, then Colima's documentation, the logs and the diagnostics.
        CommandGroup(replacing: .help) {
            let shown = HelpItem.shown(project: store.helpProject)
            ForEach(shown, id: \.self) { item in
                if item == .showLogs { Divider() }
                Button(item.title) { store.send(.helpTapped(item)) }
                    .keyboardShortcut(item == .help ? KeyboardShortcut("?", modifiers: .command) : nil)
            }
        }
        CommandGroup(replacing: .sidebar) {
            Button(store.sidebarVisible ? "Hide Sidebar" : "Show Sidebar") { store.send(.menuCommand(ShellCommands.toggleSidebar)) }
                .keyboardShortcut(ShellCommands.toggleSidebarShortcut.key, modifiers: ShellCommands.toggleSidebarShortcut.modifiers)
            Divider()
            ForEach(SidebarItem.allCases.filter { $0 != .settings && $0 != .about }, id: \.self) { item in
                Button(item.title) { store.send(.menuCommand(ShellCommands.goCommand(item))) }
                    .keyboardShortcut(KeyEquivalent(Character(item.shortcutKey)), modifiers: .command)
            }
        }
    }
}
