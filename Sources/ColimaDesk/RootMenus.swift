import ComposableArchitecture
import DeskKit
import DeskTerminal
import SwiftUI

/// The menu items of every page's `Commands.swift` (the shell's own items are `ShellMenuCommands`). An item of another page stays in its menu,
/// disabled and without its key, so one key can serve each page (Command R refreshes the page on show).
struct RootMenuCommands: Commands {
    let store: StoreOf<RootFeature>

    var body: some Commands {
        // Quit (the app menu and Command Q) goes through the menu bar feature, which asks once when a machine runs.
        // About Colima Desk opens the About page in the main window (D-041), not the standard About panel.
        CommandGroup(replacing: .appInfo) {
            Button("About Colima Desk") { store.send(.aboutMenuTapped) }
            // T10: Sparkle's Check for Updates…, right after About (as every Mac app has it).
            Button(UpdatesWords.checkForUpdates) { store.send(.checkForUpdatesMenuTapped) }
        }
        CommandGroup(replacing: .appTermination) {
            Button("Quit Colima Desk") { store.send(.menuBar(.quitTapped)) }.keyboardShortcut("q")
        }
        CommandGroup(after: .newItem) {
            items(.file)
            // Open in New Window (parity C11, OrbStack's File > Open Container in New Window ⌘I).
            Button(ItemWindows.menuTitle(store.shell.page)) { store.send(.openInNewWindow) }
                .keyboardShortcut("i", modifiers: .command)
                .disabled(store.settingsWindowIsKey || ItemWindows.ref(store.state) == nil)
            // OrbStack's File > Migrate from Docker Desktop… (D-042, parity C17).
            Divider()
            Button("Migrate from Docker Desktop…") { store.send(.migrateMenuTapped) }
                .disabled(store.showsFirstRun)
        }
        CommandGroup(after: .textEditing) { items(.edit) }
        CommandGroup(after: .toolbar) { items(.view) }
        CommandMenu("Machine") { items(.machine) }
        CommandMenu("Container") { items(.container) }
        CommandGroup(after: .windowArrangement) { items(.window) }
        CommandGroup(after: .help) { items(.help) }
    }

    @ViewBuilder
    private func items(_ menu: DeskMenuCommand.Menu) -> some View {
        // While the Settings window is key the menus act for it: its pane commands are on (it is its own window, D-033).
        let page = store.settingsWindowIsKey ? Page.settings : store.shell.page
        let keyed = RootCommands.keyed(on: page)
        let tab = store.containers.detail?.tab
        ForEach(RootCommands.menuItems.filter { $0.menu == menu }) { command in
            Button(command.title) { store.send(.menuCommand(command.id)) }
                .keyboardShortcut(keyed.contains(command.id) ? Self.shortcut(command) : nil)
                .disabled(!RootCommands.isEnabled(command.id, on: page, containersTab: tab))
        }
    }

    static func shortcut(_ command: DeskMenuCommand) -> KeyboardShortcut? {
        guard let key = command.key, let first = key.first else { return nil }
        let equivalent: KeyEquivalent = switch key {
        case "\u{8}", "\u{7f}": .delete
        case "\r": .return
        case "\u{1b}": .escape
        default: KeyEquivalent(first)
        }
        var modifiers: EventModifiers = []
        for name in command.modifiers {
            switch name {
            case "command": modifiers.insert(.command)
            case "shift": modifiers.insert(.shift)
            case "option": modifiers.insert(.option)
            case "control": modifiers.insert(.control)
            default: break
            }
        }
        return KeyboardShortcut(equivalent, modifiers: modifiers)
    }
}

/// The terminal's View menu items (`TerminalCommands`), acting on the terminal on screen (`FocusedValues.terminalModel`), so they stay
/// out of the store: the model is view state. Reconnect has no key here: Command Shift R restarts the container or machine on those pages.
struct TerminalMenuCommands: Commands {
    @FocusedValue(\.terminalModel) private var terminal

    var body: some Commands {
        CommandGroup(after: .toolbar) {
            Divider()
            ForEach(TerminalCommands.commands) { command in
                Button(command.title) { if let terminal { Self.run(command.id, on: terminal) } }
                    .keyboardShortcut(command.id == "terminal.reconnect" ? nil : RootMenuCommands.shortcut(command))
                    .disabled(terminal == nil || (command.id == "terminal.reconnect" && terminal?.state.canReconnect != true))
            }
        }
    }

    @MainActor static func run(_ id: String, on terminal: TerminalModel) {
        switch id {
        case "terminal.bigger": terminal.biggerText()
        case "terminal.smaller": terminal.smallerText()
        case "terminal.actual-size": terminal.actualSize()
        case "terminal.clear": terminal.clear()
        case "terminal.reconnect": terminal.reconnect()
        default: break
        }
    }
}
