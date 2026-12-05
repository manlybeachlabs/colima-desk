import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Terminal tab: a shell in the machine over `colima ssh` (through `ExecClient.machine`).
/// DeskTerminal (SwiftTerm) is still a placeholder in this branch, so the page draws the session as a text transcript with an input line.
/// // DS-REQUEST: swap this view for DeskTerminal's terminal view when it lands.
struct MachineTerminalView: View {
    @Bindable var store: StoreOf<MachineDetailFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            switch store.phase {
            case .idle where store.machine.status != .running, .failed where store.machine.status != .running:
                NoticeBox(tint: .orange) {
                    HStack {
                        Text("\(store.machine.name) is not running. Start it to open a terminal.").font(.castle(.body))
                        Spacer()
                    }
                }
                .accessibilityIdentifier("machines-terminal-notrunning")
            case .idle:
                Button("Open Terminal") { store.send(.connect) }.buttonStyle(.castle(.primary)).accessibilityIdentifier("machines-terminal-open")
            case .connecting:
                HStack { IndeterminateMeter().frame(width: 120); Text("Opening a shell…").font(.castle(.body)).foregroundStyle(p.text2) }
                    .accessibilityIdentifier("machines-terminal-connecting")
            case let .failed(error):
                NoticeBox(tint: .orange) { Text(error.message).font(.castle(.body)) }.accessibilityIdentifier("machines-terminal-error")
                Button("Reconnect") { store.send(.connect) }.buttonStyle(.castle(.secondary)).accessibilityIdentifier("machines-terminal-reconnect")
            case .connected, .ended:
                screen
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-terminal")
    }

    private var screen: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            CastleScroll {
                Text(store.transcript.isEmpty ? " " : store.transcript)
                    .font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text)
                    .frame(maxWidth: .infinity, alignment: .topLeading).textSelection(.enabled)
                    .padding(CastleSpace.m)
                    .accessibilityIdentifier("machines-terminal-screen")
            }
            .frame(height: 300)
            .background { CardBackground() }
            if case let .ended(code) = store.phase {
                HStack(spacing: CastleSpace.s) {
                    Text(code.map { "Session ended (exit \($0))" } ?? "Session ended").font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier("machines-terminal-ended")
                    Button("Reconnect") { store.send(.connect) }.buttonStyle(.castle(.primary, size: .small)).accessibilityIdentifier("machines-terminal-reconnect")
                }
            } else {
                HStack(spacing: CastleSpace.s) {
                    CastleField("Type a command", label: "Command", text: $store.input)
                        .onSubmit { store.send(.sendInput) }
                        .accessibilityIdentifier("machines-terminal-input")
                    Button("Send") { store.send(.sendInput) }.buttonStyle(.castle(.primary, size: .small)).accessibilityIdentifier("machines-terminal-send")
                    Button("Ctrl-C") { store.send(.interrupt) }.buttonStyle(.castle(.secondary, size: .small)).accessibilityIdentifier("machines-terminal-interrupt")
                    Button("Clear") { store.send(.clearTranscript) }.buttonStyle(.castle(.plain, size: .small)).accessibilityIdentifier("machines-terminal-clear")
                }
            }
        }
    }
}
