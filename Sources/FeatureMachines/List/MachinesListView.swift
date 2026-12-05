import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The list column: one row per machine.
struct MachinesListView: View {
    let store: StoreOf<MachinesFeature>
    @Environment(\.palette) private var p

    var body: some View {
        CastleScroll {
            LazyVStack(spacing: CastleSpace.xs) {
                ForEach(store.machines) { machine in
                    row(machine)
                }
            }
            .padding(.horizontal, CastleSpace.s)
            .padding(.bottom, CastleSpace.l)
        }
        .accessibilityIdentifier("machines-list")
    }

    @ViewBuilder
    private func row(_ machine: Machine) -> some View {
        let facts = store.state.rowFacts(machine)
        VStack(spacing: 0) {
            ListRow(machine.name, subtitle: facts.line, symbol: "server.rack", selected: store.selectedMachine == machine.name, warns: facts.warns,
                    trailing: { trailing(facts) }, action: { store.send(.select(machine.name)) })
            if facts.isBusy {
                Group {
                    if let fraction = facts.fraction { Meter(fraction) } else { IndeterminateMeter() }
                }
                .padding(.horizontal, CastleSpace.s).padding(.bottom, CastleSpace.xs)
                .accessibilityIdentifier("machines-progress-\(machine.name)")
            }
        }
        .accessibilityIdentifier("machines-row-\(machine.name)")
        .contextMenu {
            let running = machine.status == .running
            Button(running ? "Stop" : "Start") { store.send(.lifecycle(running ? .stop : .start, machine.name)) }.disabled(store.busy.contains(machine.name) || machine.status.isBusy)
            Button("Restart") { store.send(.lifecycle(.restart, machine.name)) }.disabled(!running || store.busy.contains(machine.name))
            Button("Edit…") { store.send(.editTapped(machine.name)) }
            Divider()
            Button("Delete…", role: .destructive) { store.send(.deleteTapped(machine.name)) }.disabled(store.busy.contains(machine.name))
        }
    }

    private func trailing(_ facts: MachineRowFacts) -> some View {
        HStack(spacing: CastleSpace.xs) {
            if facts.dockerContext { Badge("Docker context", tone: .accent).accessibilityIdentifier("machines-context-\(facts.name)") }
            if facts.kubernetes { Badge("Kubernetes", tone: .gray).accessibilityIdentifier("machines-k8s-\(facts.name)") }
            StatusView(facts.shape, word: facts.word, size: .row)
        }
    }
}
