import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The right column under the toolbar row (which has the tabs and Start / Stop / Restart): the chosen tab; on Info first the whole name with
/// the machine's state, then Edit, Containers and Delete. No head row (OrbStack's detail has none).
struct MachineDetailView: View {
    let store: StoreOf<MachineDetailFeature>
    let page: StoreOf<MachinesFeature>
    @Environment(\.palette) private var p

    var body: some View {
        let machine = store.machine
        let facts = page.state.rowFacts(machine)
        let busy = page.busy.contains(machine.name) || machine.status.isBusy
        let running = machine.status == .running
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                // Never the summary line twice (item 5): the progress line only when it says something else.
                if (facts.isBusy || facts.warns), facts.line != MachineRowFacts.facts(machine) {
                    Text(facts.line).font(.castle(.body)).foregroundStyle(facts.warns ? p.orangeInk : p.text2).accessibilityIdentifier("machines-detail-progress")
                }
                switch store.tab {
                case .info:
                    HStack(alignment: .firstTextBaseline, spacing: CastleSpace.m) {
                        Text(machine.name).font(.castle(.callout, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                            .accessibilityIdentifier("machines-detail-name")
                        Spacer(minLength: CastleSpace.s)
                        StatusView(facts.shape, word: facts.word, size: .row).accessibilityIdentifier("machines-detail-state")
                    }
                    actions(machine: machine, running: running, busy: busy)
                    if let line = page.state.dockerWaitingLine(machine) {
                        // T7: the chosen machine is stopped; its context is kept, docker commands wait for it. Start, never "Use".
                        HStack(spacing: CastleSpace.s) {
                            Image(systemName: "apple.terminal").foregroundStyle(p.orangeInk).accessibilityHidden(true)
                            Text(line).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                                .accessibilityIdentifier("machines-detail-docker-waiting")
                            Spacer(minLength: CastleSpace.s)
                            Button("Start \(machine.name)") { page.send(.lifecycle(.start, machine.name)) }
                                .buttonStyle(.castle(.primary, size: .small)).fixedSize()
                                .accessibilityIdentifier("machines-detail-docker-start")
                        }
                        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s)
                        .background(p.fill, in: RoundedRectangle(cornerRadius: 8))
                        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-detail-docker")
                    }
                    MachineInfoView(state: store.state, onKubernetes: { page.send(.kubernetesSwitchTapped(machine.name, on: $0)) }, kubernetesBusy: busy)
                case .terminal: MachineTerminalView(store: store, page: page)
                case .stats: MachineStatsView(store: store, page: page)
                case .logs: MachineLogsView(store: store)
                }
            }
            .padding(.horizontal, CastleSpace.l).padding(.top, CastleSpace.m).padding(.bottom, CastleSpace.xl)
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-detail")
    }

    /// The action row: with words when they fit the detail column (520 in the window), else icons only (each keeps its label for VoiceOver and help).
    private func actions(machine: Machine, running: Bool, busy: Bool) -> some View {
        ViewThatFits(in: .horizontal) {
            actionRow(machine: machine, running: running, busy: busy, compact: false)
            actionRow(machine: machine, running: running, busy: busy, compact: true)
        }
    }

    @ViewBuilder
    private func label(_ title: String, _ symbol: String, compact: Bool) -> some View {
        if compact { Image(systemName: symbol).font(.system(size: CastleScale.body, weight: .medium)).accessibilityLabel(title).help(title) } else { IconLabel(title, symbol: symbol) }
    }

    private func actionRow(machine: Machine, running: Bool, busy: Bool, compact: Bool) -> some View {
        HStack(spacing: CastleSpace.s) {
            Button { page.send(.editTapped(machine.name)) } label: { label("Edit", "slider.horizontal.3", compact: compact) }
                .buttonStyle(.castle(.secondary)).disabled(busy).accessibilityIdentifier("machines-edit")
            Button { page.send(.showContainers(machine.name)) } label: { label("Containers", "shippingbox", compact: compact) }
                .buttonStyle(.castle(.secondary)).disabled(!running).accessibilityIdentifier("machines-show-containers")
            Spacer(minLength: 0)
            Button { page.send(.deleteTapped(machine.name)) } label: { label("Delete", "trash", compact: compact) }
                .buttonStyle(.castle(.destructive)).disabled(busy).accessibilityIdentifier("machines-delete")
        }
    }
}
