import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The detail of a machine being created (T4): the same steps and words as the New Machine sheet, the config being created, the time so
/// far, Colima's latest line and Cancel…, from the press until the machine is running; then the normal detail.
struct MachineCreatingView: View {
    let store: StoreOf<MachinesFeature>
    let name: String
    let facts: CreateProgressFacts
    @Environment(\.palette) private var p

    var body: some View {
        let config = store.state.creatingConfig(name)
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(OperationProgress.title(.create, machine: name)).font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                        .accessibilityIdentifier("machines-creating-title")
                    Text(MachineRowFacts.facts(config)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1)
                        .accessibilityIdentifier("machines-creating-config")
                }
                StepProgressView(rows: facts.rows, line: facts.line, fraction: facts.fraction, total: facts.total, idPrefix: "machines-creating")
                Text(config.activate ? "The first machine takes 1 to 5 minutes. Progress also shows in the menu bar." : "Progress also shows in the menu bar.")
                    .font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("machines-creating-note")
                HStack {
                    Spacer()
                    Button("Cancel…") { store.send(.createCancelTapped(name)) }.buttonStyle(.castle(.secondary))
                        .accessibilityIdentifier("machines-creating-cancel")
                }
            }
            .padding(.horizontal, CastleSpace.l).padding(.bottom, CastleSpace.xl)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-creating")
    }
}
