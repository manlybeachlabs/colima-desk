import AppKit
import CastleDesign
import DeskKit
import SwiftTerm
import SwiftUI

/// The terminal with its small toolbar (text size, copy, paste, clear) and a status line that shows only when the shell ended or could not open.
/// `staticLines` draws a fixed screen instead of a live one (the snapshot renderer cannot draw an AppKit view).
public struct TerminalPaneView: View {
    @Environment(\.palette) private var p
    let model: TerminalModel
    let staticLines: [String]?

    public init(model: TerminalModel, staticLines: [String]? = nil) {
        self.model = model
        self.staticLines = staticLines
    }

    public var body: some View {
        let theme = TerminalTheme(palette: p)
        VStack(spacing: 0) {
            toolbar
            Rectangle().fill(p.sep).frame(height: 1)
            screen(theme)
            if let status = model.state.statusText { statusLine(status) }
        }
        .background(p.card)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("terminal-pane")
        .onDisappear { model.close() }
    }

    @ViewBuilder
    private func screen(_ theme: TerminalTheme) -> some View {
        if let staticLines {
            StaticScreen(lines: staticLines, theme: theme, fontSize: model.settings.fontSize)
                .accessibilityIdentifier("terminal-view")
        } else {
            LiveTerminalView(model: model, theme: theme, settings: model.settings)
                .accessibilityIdentifier("terminal-view")
                .accessibilityLabel("Terminal for \(model.title)")
        }
    }

    private var toolbar: some View {
        HStack(spacing: CastleSpace.s) {
            Text(model.title).font(.castle(.caption, .medium)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: CastleSpace.m)
            Button { model.smallerText() } label: { Image(systemName: "textformat.size.smaller") }
                .disabled(!model.settings.canShrink).help("Smaller text").accessibilityLabel("Smaller text").accessibilityIdentifier("terminal-font-smaller")
            Button { model.actualSize() } label: { Text("\(model.settings.fontSize)").monospacedDigit() }
                .help("Actual size").accessibilityLabel("Actual size, \(model.settings.fontSize) point").accessibilityIdentifier("terminal-font-reset")
            Button { model.biggerText() } label: { Image(systemName: "textformat.size.larger") }
                .disabled(!model.settings.canGrow).help("Bigger text").accessibilityLabel("Bigger text").accessibilityIdentifier("terminal-font-bigger")
            Button { model.copy() } label: { Image(systemName: model.copied.isCopied ? "checkmark" : "doc.on.doc") }
                .help("Copy").accessibilityLabel(model.copied.isCopied ? "Copied" : "Copy").accessibilityIdentifier("terminal-copy")
            Button { model.paste() } label: { Image(systemName: "doc.on.clipboard") }
                .help("Paste").accessibilityLabel("Paste").accessibilityIdentifier("terminal-paste")
            Button { model.clear() } label: { Image(systemName: "eraser") }
                .help("Clear").accessibilityLabel("Clear").accessibilityIdentifier("terminal-clear")
        }
        .buttonStyle(.castle(.plain, size: .small))
        .padding(.horizontal, CastleSpace.m)
        .padding(.vertical, CastleSpace.s)
    }

    private func statusLine(_ text: String) -> some View {
        let failed: Bool = { if case .failed = model.state { return true } else { return false } }()
        return VStack(spacing: 0) {
            Rectangle().fill(p.sep).frame(height: 1)
            HStack(spacing: CastleSpace.s) {
                Image(systemName: failed ? "exclamationmark.triangle.fill" : "info.circle")
                    .foregroundStyle(failed ? p.orange : p.text2).accessibilityHidden(true)
                Text(text).font(.castle(.caption)).foregroundStyle(failed ? p.orangeInk : p.text2).lineLimit(2)
                Spacer(minLength: CastleSpace.m)
                if model.state.canReconnect {
                    Button("Reconnect") { model.reconnect() }
                        .buttonStyle(.castle(.secondary, size: .small))
                        .keyboardShortcut("r")
                        .accessibilityIdentifier("terminal-reconnect")
                }
            }
            .padding(.horizontal, CastleSpace.m)
            .padding(.vertical, CastleSpace.s)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("terminal-status")
    }
}

/// A fixed screen of text for pictures: lines in the theme's colours and the terminal font.
struct StaticScreen: View {
    let lines: [String]
    let theme: TerminalTheme
    let fontSize: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line.isEmpty ? " " : line)
                    .font(.system(size: CGFloat(fontSize), design: .monospaced))
                    .foregroundStyle(theme.foreground.color)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            Spacer(minLength: 0)
        }
        .padding(CastleSpace.m)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(theme.background.color)
        .clipped()
    }
}

/// Hosts a SwiftTerm `TerminalView` and wires it to a `TerminalModel`.
struct LiveTerminalView: NSViewRepresentable {
    let model: TerminalModel
    let theme: TerminalTheme
    let settings: TerminalSettings

    func makeCoordinator() -> Coordinator { Coordinator(model: model) }

    func makeNSView(context: Context) -> ThemedTerminalView {
        let view = ThemedTerminalView(frame: NSRect(x: 0, y: 0, width: 640, height: 400))
        view.terminalDelegate = context.coordinator
        view.optionAsMetaKey = true
        view.apply(theme: theme, settings: settings)
        context.coordinator.attach(view)
        return view
    }

    func updateNSView(_ view: ThemedTerminalView, context: Context) {
        view.apply(theme: theme, settings: settings)
    }

    static func dismantleNSView(_ view: ThemedTerminalView, coordinator: Coordinator) { coordinator.detach() }

    @MainActor
    final class Coordinator: NSObject, @MainActor TerminalViewDelegate {
        private let model: TerminalModel
        private weak var view: ThemedTerminalView?
        private var fallback: Task<Void, Never>?

        init(model: TerminalModel) { self.model = model }

        func attach(_ view: ThemedTerminalView) {
            self.view = view
            model.screen = view
            model.onNewSession = { [weak view] in view?.resetScreen() }
            model.onOutput = { [weak view] bytes in view?.feed(byteArray: bytes[...]) }
            // The first layout reports the real size; connect then. Fall back if no layout happens.
            fallback = Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(400))
                self?.connectIfIdle()
            }
            Task { @MainActor [weak view] in view?.window?.makeFirstResponder(view) }
        }

        func detach() {
            fallback?.cancel()
            model.onOutput = nil
            model.onNewSession = nil
            model.screen = nil
            model.close()
        }

        private func connectIfIdle() {
            guard model.state == .idle, let view else { return }
            let t = view.getTerminal()
            model.connect(size: TerminalSize(columns: max(t.cols, 20), rows: max(t.rows, 5)))
            view.window?.makeFirstResponder(view)
        }

        // MARK: TerminalViewDelegate

        func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {
            let size = TerminalSize(columns: newCols, rows: newRows)
            if model.state == .idle {
                fallback?.cancel()
                model.connect(size: size)
                source.window?.makeFirstResponder(source)
            } else {
                model.resize(size)
            }
        }

        func send(source: TerminalView, data: ArraySlice<UInt8>) { model.send(Array(data)) }
        func setTerminalTitle(source: TerminalView, title: String) {}
        func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
        func scrolled(source: TerminalView, position: Double) {}
        func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}

        func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {
            if let url = URL(string: link), ["http", "https"].contains(url.scheme?.lowercased()) { NSWorkspace.shared.open(url) }
        }

        func clipboardCopy(source: TerminalView, content: Data) {
            if let text = String(data: content, encoding: .utf8) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
        }
    }
}

/// SwiftTerm's view with the Castle theme, text size and scrollback applied, and the few things the model asks of it.
final class ThemedTerminalView: TerminalView, TerminalScreen {
    private var applied: (TerminalTheme, TerminalSettings)?

    func apply(theme: TerminalTheme, settings: TerminalSettings) {
        if let applied, applied.0 == theme, applied.1 == settings { return }
        if applied?.0 != theme {
            installColors(theme.terminalColors)
            nativeBackgroundColor = TerminalTheme.nsColor(theme.background)
            nativeForegroundColor = TerminalTheme.nsColor(theme.foreground)
            caretColor = TerminalTheme.nsColor(theme.cursor)
        }
        if applied?.1.fontSize != settings.fontSize {
            font = NSFont.monospacedSystemFont(ofSize: CGFloat(settings.fontSize), weight: .regular)
        }
        if applied?.1.scrollback != settings.scrollback { getTerminal().changeHistorySize(settings.scrollback) }
        applied = (theme, settings)
    }

    var selectedText: String? { selection.getSelectedText() }
    var bracketedPasteMode: Bool { getTerminal().bracketedPasteMode }

    func clearScreen() {
        getTerminal().clearScrollback()
        feed(text: "\u{1b}[2J\u{1b}[3J\u{1b}[H")
    }

    /// A new session starts on a blank screen.
    func resetScreen() { getTerminal().resetToInitialState() }

    override func accessibilityRole() -> NSAccessibility.Role? { .textArea }
}
