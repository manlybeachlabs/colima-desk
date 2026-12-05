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
            VStack(spacing: CastleSpace.xs) {
                ForEach(store.machines) { machine in
                    row(machine)
                }
            }
            .padding(.horizontal, CastleSpace.s)
            .padding(.bottom, CastleSpace.l)
        }
        .focusable()
        .onMoveCommand { direction in
            switch direction {
            case .up: store.send(.moveSelection(-1))
            case .down: store.send(.moveSelection(1))
            default: break
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-list")
    }

    @ViewBuilder
    private func row(_ machine: Machine) -> some View {
        let facts = store.state.rowFacts(machine)
        VStack(spacing: 0) {
            let selected = store.selectedMachine == machine.name
            ListRow(machine.name, subtitle: facts.line, symbol: "server.rack", selected: selected, warns: facts.warns,
                    trailing: { trailing(facts, selected: selected) }, action: { store.send(.select(machine.name)) })
                .accessibilityIdentifier("machines-row-\(machine.name)")
            if facts.isBusy {
                Group {
                    if let fraction = facts.fraction { Meter(fraction) } else { IndeterminateMeter() }
                }
                .padding(.horizontal, CastleSpace.s).padding(.bottom, CastleSpace.xs)
                .accessibilityIdentifier("machines-progress-\(machine.name)")
            }
        }
        .contextMenu {
            let running = machine.status == .running
            Button(running ? "Stop" : "Start") { store.send(.lifecycle(running ? .stop : .start, machine.name)) }.disabled(store.busy.contains(machine.name) || machine.status.isBusy)
            if store.forceStopOffered.contains(machine.name) {
                Button("Force Stop") { store.send(.lifecycle(.forceStop, machine.name)) }.disabled(store.busy.contains(machine.name))
            }
            Button("Restart") { store.send(.lifecycle(.restart, machine.name)) }.disabled(!running || store.busy.contains(machine.name))
            Button("Edit…") { store.send(.editTapped(machine.name)) }.disabled(store.busy.contains(machine.name) || machine.status.isBusy)
            Divider()
            Button("Delete…", role: .destructive) { store.send(.deleteTapped(machine.name)) }.disabled(store.busy.contains(machine.name))
        }
    }

    private func trailing(_ facts: MachineRowFacts, selected: Bool) -> some View {
        HStack(spacing: CastleSpace.xs) {
            // Short words: the list column is 352 wide (the contract), and the name must keep its room.
            if selected {
                // On the accent fill the badges and the status word are white, so they read in light and dark.
                if facts.dockerContext { whiteTag("Context").accessibilityLabel("Docker context").accessibilityIdentifier("machines-context-\(facts.name)") }
                if facts.kubernetes { whiteTag("K8s").accessibilityLabel("Kubernetes").accessibilityIdentifier("machines-k8s-\(facts.name)") }
                Text(facts.word).font(.castle(.body)).foregroundStyle(Color.white)
            } else {
                if facts.dockerContext { Badge("Context", tone: .accent).accessibilityLabel("Docker context").accessibilityIdentifier("machines-context-\(facts.name)") }
                if facts.kubernetes { Badge("K8s", tone: .gray).accessibilityLabel("Kubernetes").accessibilityIdentifier("machines-k8s-\(facts.name)") }
                StatusView(facts.shape, word: facts.word, size: .row)
            }
        }
    }

    private func whiteTag(_ text: String) -> some View {
        Text(text).font(.castle(.caption, .medium)).foregroundStyle(Color.white)
            .padding(.horizontal, CastleSpace.s).padding(.vertical, 2)
            .background(Capsule().fill(Color.white.opacity(0.22)))
    }
}
