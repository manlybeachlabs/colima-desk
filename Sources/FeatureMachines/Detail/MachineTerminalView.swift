import CastleDesign
import ComposableArchitecture
import DeskKit
import DeskTerminal
import SwiftUI

/// The Terminal tab: a shell in the machine over `colima ssh` (through `ExecClient.machine`), drawn by DeskTerminal's pane.
/// The pane owns its `TerminalModel` and session; a stopped machine shows a notice instead.
struct MachineTerminalView: View {
    @Bindable var store: StoreOf<MachineDetailFeature>
    @Environment(\.terminalExec) private var exec

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            if store.machine.status != .running {
                NoticeBox(tint: .orange) {
                    HStack {
                        Text("\(store.machine.name) is not running. Start it to open a terminal.").font(.castle(.body))
                        Spacer()
                    }
                }
                .accessibilityIdentifier("machines-terminal-notrunning")
            } else {
                let name = store.machine.name, exec = exec
                OwnedTerminalPane(title: name) { size in try await exec.machine(name, size) }
                    .id(name)
                    .frame(minHeight: 300)
                    .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card))
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-terminal")
    }
}
