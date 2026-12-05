import ComposableArchitecture
import DeskKit
import SwiftUI

/// The menu items of every page's `Commands.swift` (the shell's own items are `ShellMenuCommands`). An item of another page stays in its menu,
/// disabled and without its key, so one key can serve each page (Command R refreshes the page on show).
struct RootMenuCommands: Commands {
    let store: StoreOf<RootFeature>

    var body: some Commands {
        CommandGroup(after: .newItem) { items(.file) }
        CommandGroup(after: .textEditing) { items(.edit) }
        CommandGroup(after: .toolbar) { items(.view) }
        CommandMenu("Machine") { items(.machine) }
        CommandMenu("Container") { items(.container) }
        CommandGroup(after: .windowArrangement) { items(.window) }
        CommandGroup(after: .help) { items(.help) }
    }

    @ViewBuilder
    private func items(_ menu: DeskMenuCommand.Menu) -> some View {
        let page = store.shell.page
        let keyed = RootCommands.keyed(on: page)
        ForEach(RootCommands.menuItems.filter { $0.menu == menu }) { command in
            Button(command.title) { store.send(.menuCommand(command.id)) }
                .keyboardShortcut(keyed.contains(command.id) ? Self.shortcut(command) : nil)
                .disabled(!RootCommands.isActive(command.id, on: page))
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
