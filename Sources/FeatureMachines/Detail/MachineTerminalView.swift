import CastleDesign
import ComposableArchitecture
import DeskKit
import DeskTerminal
import SwiftUI

/// The Terminal tab: a shell in the machine over `colima ssh` (through `ExecClient.machine`, taken by the reducer), drawn by DeskTerminal's pane.
/// The pane owns its `TerminalModel` and session (view state: the model holds a live session and an AppKit view); a stopped machine shows a notice
/// with a Start button instead.
struct MachineTerminalView: View {
    let store: StoreOf<MachineDetailFeature>
    let page: StoreOf<MachinesFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            if store.machine.status != .running {
                NoticeBox(tint: .orange) {
                    HStack {
                        Text("\(store.machine.name) is not running. Start it to open a terminal.").font(.castle(.body))
                            .accessibilityIdentifier("machines-terminal-notrunning")
                        Spacer()
                        Button { page.send(.lifecycle(.start, store.machine.name)) } label: { IconLabel("Start", symbol: "play.fill") }
                            .buttonStyle(.castle(.secondary, size: .small))
                            .disabled(page.busy.contains(store.machine.name) || store.machine.status.isBusy)
                            .accessibilityIdentifier("machines-terminal-start")
                    }
                }
            } else if let picture = store.picture {
                let model = pictureModel(picture, title: store.machine.name)
                TerminalPaneView(model: model, staticLines: picture.lines)
                    .frame(minHeight: 300)
                    .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card))
            } else if let opener = store.terminalOpener {
                let name = store.machine.name
                OwnedTerminalPane(title: name) { size in try await opener.open(name, size) }
                    .id(name)
                    .frame(minHeight: 300)
                    .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card))
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-terminal")
    }

    @MainActor
    private func pictureModel(_ picture: MachineTerminalPicture, title: String) -> TerminalModel {
        let model = TerminalModel(title: title) { _ in throw DeskError.notBuiltYet }
        model.showForPicture(picture.state)
        return model
    }
}
