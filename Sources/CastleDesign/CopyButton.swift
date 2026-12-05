import Observation
import SwiftUI

// The one button that copies something: after a copy that worked it says "Copied" for three seconds and then goes back to its old look; a copy that did not work says nothing and the button stays as it is.
// Only the words (and the icon) change: the button's accessibility id is the same, and its accessibility label is "Copied" for the three seconds. A second press inside the three seconds starts the three seconds again.

/// What a copy button remembers: whether it says "Copied" now. A pure value of the clock, so a test releases the sleep by hand.
@MainActor @Observable
public final class CopyConfirmation {
    /// How long "Copied" stays by default.
    public static let defaultHold: TimeInterval = 3
    /// "Copied" is on show.
    public private(set) var isCopied = false
    /// How long "Copied" stays: three seconds.
    public let hold: TimeInterval
    /// The wait of the three seconds. The default really sleeps; a test gives one it releases by hand. A wait that is cancelled returns at once and must not end a newer one (see `generation`).
    public typealias Sleep = @Sendable (TimeInterval) async -> Void
    @ObservationIgnored private let sleep: Sleep
    @ObservationIgnored private var timer: Task<Void, Never>?
    /// Counts the copies that worked: the wait of an earlier copy, released late, finds a newer number and does nothing.
    @ObservationIgnored private var generation = 0

    public init(hold: TimeInterval = CopyConfirmation.defaultHold, sleep: @escaping Sleep = { seconds in try? await Task.sleep(for: .seconds(seconds)) }) {
        self.hold = hold; self.sleep = sleep
    }

    /// Runs the copy; only when it returned true "Copied" shows, and its three seconds start again (a second press inside them restarts them). A copy that did not work changes nothing: not even a "Copied"
    /// that is still on show from the press before is taken away early. Returns what the copy returned.
    @discardableResult
    public func run(_ copy: () -> Bool) -> Bool {
        guard copy() else { return false }
        timer?.cancel()
        generation += 1
        let mine = generation
        isCopied = true
        timer = Task { [weak self, sleep, hold] in
            await sleep(hold)
            guard !Task.isCancelled, let self, self.generation == mine else { return }
            self.isCopied = false
            self.timer = nil
        }
        return true
    }

    /// The view went away (the sheet closed, the window closed): the wait stops and the next time starts from the old look.
    public func cancel() {
        timer?.cancel(); timer = nil
        generation += 1
        isCopied = false
    }
}

/// A button that copies: `action` returns whether the copy worked ("Copied" shows only then).
public struct CopyButton: View {
    /// The words of the button after a copy that worked.
    public static let copiedTitle = "Copied"

    /// What a screen reader calls the button: "Copied" while it says so, the title otherwise.
    public static func accessibilityLabel(title: String, copied: Bool) -> String { copied ? copiedTitle : title }

    let title: String
    let symbol: String?
    let iconOnly: Bool
    let id: String
    let kind: CastleButtonKind
    let size: CastleButtonSize
    let inline: CastleScale.Name?
    let spoken: String?
    let helpText: String?
    let action: () -> Bool
    let shared: CopyConfirmation?
    @State private var own = CopyConfirmation()
    @Environment(\.palette) private var p

    /// `symbol` (an SF Symbol name) goes in front of the title (nil: the title alone); `iconOnly` draws the symbol alone (the title is then its accessibility label and help). `confirmation` lets two buttons of one sheet that copy the
    /// same thing say "Copied" together; without it the button keeps its own. `inline` draws the button as a link inside a line of text (a "Copy" after a command: no fill, the link colour,
    /// that type size, the words aligned to the left); `kind` and `size` then do not apply. `helpText` is the hover text of a button with words (none by default). `spoken` is what a screen reader calls it when it does not say "Copied" ("Copy the command" for the word "Copy").
    public init(_ title: String, symbol: String? = nil, iconOnly: Bool = false, id: String, kind: CastleButtonKind = .secondary, size: CastleButtonSize = .regular, inline: CastleScale.Name? = nil,
                spoken: String? = nil, helpText: String? = nil, confirmation: CopyConfirmation? = nil, action: @escaping () -> Bool) {
        self.title = title; self.symbol = symbol; self.iconOnly = iconOnly; self.id = id; self.kind = kind; self.size = size; self.inline = inline; self.spoken = spoken; self.helpText = helpText
        self.shared = confirmation; self.action = action
    }

    private var confirmation: CopyConfirmation { shared ?? own }

    public var body: some View {
        let copied = confirmation.isCopied
        let label = Self.accessibilityLabel(title: spoken ?? title, copied: copied)
        let button = Button { confirmation.run(action) } label: {
            // Both looks are laid out and only one is drawn, so the button keeps the width of the wider one and does not push its neighbours when it changes.
            ZStack(alignment: inline == nil ? .center : .leading) {
                face(title, symbol).opacity(copied ? 0 : 1)
                face(Self.copiedTitle, symbol == nil ? nil : "checkmark").opacity(copied ? 1 : 0)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
        }
        look(button)
            .accessibilityIdentifier(id)
            .help(iconOnly ? label : (helpText ?? ""))
            .onDisappear { confirmation.cancel() }
    }

    @ViewBuilder private func look(_ button: some View) -> some View {
        if let inline { button.buttonStyle(.plain).font(.castle(inline)).foregroundStyle(p.link) }
        else { button.buttonStyle(.castle(kind, size: size)) }
    }

    @ViewBuilder private func face(_ text: String, _ symbol: String?) -> some View {
        if iconOnly, let symbol { Image(systemName: symbol).font(.system(size: CastleScale.body, weight: .medium)) }
        else if let symbol { IconLabel(text, symbol: symbol) }
        else { Text(text) }
    }
}
