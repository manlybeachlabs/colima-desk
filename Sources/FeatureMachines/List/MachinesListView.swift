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
                ForEach(store.state.rows) { machine in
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
                    trailing: { trailing(facts) }, action: { store.send(.select(machine.name)) })
                // ListRow combines its children for Accessibility (the badge's own id is not reachable): the row's value carries the facts.
                .accessibilityValue(MachineRowFacts.accessibilityValue(facts))
                .accessibilityIdentifier("machines-row-\(machine.name)")
                // Double-click a stopped machine to start it (OrbStack's "double-click to start it").
                .simultaneousGesture(TapGesture(count: 2).onEnded { store.send(.rowDoubleClicked(machine.name)) })
                .help(machine.status == .stopped ? "Double-click to start \(machine.name)" : "")
            if facts.isBusy {
                Group {
                    if let fraction = facts.fraction { Meter(fraction) } else { IndeterminateMeter() }
                }
                .padding(.horizontal, CastleSpace.s).padding(.bottom, CastleSpace.xs)
                .accessibilityIdentifier("machines-progress-\(machine.name)")
            }
        }
        .contextMenu {
            if !store.state.isPlaceholder(machine.name) { menu(machine) }
        }
    }

    @ViewBuilder
    private func menu(_ machine: Machine) -> some View {
        do {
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

    private func trailing(_ facts: MachineRowFacts) -> some View {
        HStack(spacing: CastleSpace.xs) {
            // Short words: the list column is 352 wide (the contract), and the name must keep its room. The selected row is grey, so the badges and the status keep their own colours.
            if facts.showsBadges, facts.dockerContext {
                Label("Docker", systemImage: "apple.terminal").labelStyle(.titleAndIcon).lineLimit(1).fixedSize()
                    .font(.castle(.caption, .semibold)).foregroundStyle(p.accent)
                    .padding(.horizontal, 6).padding(.vertical, 2).background(p.accentSoft, in: Capsule())
                    .help("docker commands in Terminal use this machine.")
                    .accessibilityElement(children: .ignore).accessibilityLabel("Docker")
                    .accessibilityIdentifier("machines-context-\(facts.name)")
            }
            // The engine, like the Docker badge (D-039): "Krunkit", "VZ", "QEMU".
            if facts.showsBadges {
                Badge(facts.engine, tone: .gray).help(EngineWords.name(MachineRowFacts.vmType(facts.engine)))
                    .accessibilityLabel("\(facts.engine) engine").accessibilityIdentifier("machines-engine-\(facts.name)")
            }
            if facts.showsBadges, facts.kubernetes { Badge("K8s", tone: .gray).accessibilityLabel("Kubernetes").accessibilityIdentifier("machines-k8s-\(facts.name)") }
            StatusView(facts.shape, word: facts.word, size: .row)
        }
    }
}
