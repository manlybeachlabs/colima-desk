/// A menu command a feature adds to the app menus (its `Commands.swift`). The app root turns them into SwiftUI commands.
public struct DeskMenuCommand: Identifiable, Equatable, Sendable {
    public enum Menu: String, Sendable { case file, edit, view, machine, container, window, help }
    public let id: String
    public var title: String
    public var menu: Menu
    /// Key equivalent, for example "n"; nil for none.
    public var key: String?
    /// Modifier names: "command", "shift", "option", "control".
    public var modifiers: [String]

    public init(id: String, title: String, menu: Menu, key: String? = nil, modifiers: [String] = ["command"]) {
        self.id = id
        self.title = title
        self.menu = menu
        self.key = key
        self.modifiers = modifiers
    }
}
