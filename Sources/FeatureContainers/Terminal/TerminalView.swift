import AppKit
import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Terminal tab. // DS-REQUEST: draws a `TerminalTranscript` and a typing field until `DeskTerminal` offers the real emulator view over a `TerminalSession`.
public struct TerminalView: View {
    @Bindable var store: StoreOf<TerminalFeature>
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @State private var typed = ""

    public init(store: StoreOf<TerminalFeature>) { self.store = store }

    public var body: some View {
        VStack(spacing: 0) {
            toolbar
            Divider().overlay(p.sep)
            screen
            if store.status == .connected { inputBar }
            footer
        }
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("terminal-root")
        .onAppear { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
    }

    private var toolbar: some View {
        HStack(spacing: CastleSpace.s) {
            Text("Shell").font(.castle(.body)).foregroundStyle(p.text2)
            SegmentedChoice(TerminalFeature.Shell.allCases.map(\.rawValue), selection: TerminalFeature.Shell.allCases.firstIndex(of: store.shell) ?? 0) {
                store.send(.shellChanged(TerminalFeature.Shell.allCases[$0]))
            }
            .accessibilityLabel("Shell").accessibilityIdentifier("terminal-shell")
            statusBadge
            Spacer()
            Button { store.send(.interruptPressed) } label: { Label("Ctrl-C", systemImage: "stop.circle") }
                .buttonStyle(.castle(.secondary)).disabled(store.status != .connected).accessibilityIdentifier("terminal-interrupt")
            Button { store.send(.copyPressed) } label: { Label(store.copied ? "Copied" : "Copy", systemImage: store.copied ? "checkmark" : "doc.on.doc") }
                .buttonStyle(.castle(.secondary)).keyboardShortcut("c", modifiers: [.command, .shift]).accessibilityIdentifier("terminal-copy")
            Button { if let text = NSPasteboard.general.string(forType: .string) { store.send(.paste(text)) } } label: { Label("Paste", systemImage: "doc.on.clipboard") }
                .buttonStyle(.castle(.secondary)).keyboardShortcut("v", modifiers: [.command, .shift])
                .disabled(store.status != .connected).accessibilityIdentifier("terminal-paste")
        }
        .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s)
    }

    @ViewBuilder private var statusBadge: some View {
        switch store.status {
        case .idle, .connecting: Badge("Connecting", tone: .gray).accessibilityIdentifier("terminal-status")
        case .connected: Badge("Connected", tone: .green).accessibilityIdentifier("terminal-status")
        case let .ended(code): Badge(code.map { "Ended (exit \($0))" } ?? "Ended", tone: .gray).accessibilityIdentifier("terminal-status")
        case .waitingForContainer: Badge("Waiting for the container", tone: .orange).accessibilityIdentifier("terminal-status")
        case .failed: Badge("Not connected", tone: .red).accessibilityIdentifier("terminal-status")
        }
    }

    @ViewBuilder private var screen: some View {
        if case let .failed(error) = store.status {
            ErrorScreen(title: failedTitle(error), sentence: error.recovery ?? error.message, details: error.message, id: "terminal-error") { store.send(.reconnectPressed) }
        } else {
            let plain = Text(store.transcript.text.isEmpty ? " " : store.transcript.text)
                .font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(CastleSpace.l)
            let text = Group { if isStatic { plain } else { plain.textSelection(.enabled) } }.accessibilityIdentifier("terminal-screen")
            if isStatic {
                text.frame(maxHeight: .infinity, alignment: .topLeading).clipped().background(p.card)
            } else {
                ScrollViewReader { proxy in
                    ScrollView { VStack(spacing: 0) { text; Color.clear.frame(height: 1).id("terminal-bottom") } }
                        .onChange(of: store.transcript) { proxy.scrollTo("terminal-bottom", anchor: .bottom) }
                }
                .background(p.card)
            }
        }
    }

    private func failedTitle(_ error: DeskError) -> String {
        error.message.contains("not running") ? "Start the container first" : "Can't open a terminal"
    }

    private var inputBar: some View {
        HStack(spacing: CastleSpace.s) {
            Text("$").font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text3)
            CastleField("Type a command and press Return", label: "Terminal input", text: $typed, font: .system(size: CastleScale.body, design: .monospaced))
                .onSubmit { store.send(.input(typed + "\r")); typed = "" }
                .accessibilityIdentifier("terminal-input")
        }
        .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s)
    }

    @ViewBuilder private var footer: some View {
        switch store.status {
        case let .ended(code):
            HStack {
                Text("Session ended" + (code.map { " (exit \($0))" } ?? "")).font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier("terminal-ended-note")
                Spacer()
                Button("Reconnect") { store.send(.reconnectPressed) }.buttonStyle(.castle(.primary, size: .small)).accessibilityIdentifier("terminal-reconnect")
            }
            .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s).background(p.card)
        case .waitingForContainer:
            HStack {
                Text("The session was cut off. Waiting for the container to run again.").font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier("terminal-waiting-note")
                Spacer()
                Button("Reconnect Now") { store.send(.reconnectPressed) }.buttonStyle(.castle(.secondary, size: .small)).accessibilityIdentifier("terminal-reconnect")
            }
            .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s).background(p.card)
        default:
            EmptyView()
        }
    }
}
