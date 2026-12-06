import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The right column: the machine's head, its actions, and the Info, Terminal, Stats and Logs tabs.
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
                HStack(alignment: .center, spacing: CastleSpace.m) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(machine.name).font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                            .accessibilityIdentifier("machines-detail-name")
                        Text(MachineRowFacts.facts(machine)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1)
                    }
                    Spacer(minLength: CastleSpace.s)
                    StatusView(facts.shape, word: facts.word, size: .head).accessibilityIdentifier("machines-detail-state")
                }
                // Never the summary line twice (item 5): the progress line only when it says something else.
                if (facts.isBusy || facts.warns), facts.line != MachineRowFacts.facts(machine) {
                    Text(facts.line).font(.castle(.body)).foregroundStyle(facts.warns ? p.orangeInk : p.text2).accessibilityIdentifier("machines-detail-progress")
                }
                actions(machine: machine, running: running, busy: busy)
                CastleTabBar(MachineDetailFeature.Tab.allCases.map { .init($0.title, symbol: $0.symbol, id: "machines-tab-\($0.title.lowercased())") }, selection: store.tab.rawValue) {
                    store.send(.selectTab(MachineDetailFeature.Tab(rawValue: $0) ?? .info))
                }
                .accessibilityIdentifier("machines-tabs")
                switch store.tab {
                case .info: MachineInfoView(state: store.state)
                case .terminal: MachineTerminalView(store: store, page: page)
                case .stats: MachineStatsView(store: store, page: page)
                case .logs: MachineLogsView(store: store)
                }
            }
            .padding(.horizontal, CastleSpace.l).padding(.bottom, CastleSpace.xl)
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
            if running {
                Button { page.send(.lifecycle(.stop, machine.name)) } label: { label("Stop", "stop.fill", compact: compact) }
                    .buttonStyle(.castle(.secondary)).disabled(busy).accessibilityIdentifier("machines-stop")
                if page.forceStopOffered.contains(machine.name) {
                    Button { page.send(.lifecycle(.forceStop, machine.name)) } label: { label("Force Stop", "xmark.octagon", compact: compact) }
                        .buttonStyle(.castle(.destructive)).disabled(busy).accessibilityIdentifier("machines-force-stop")
                }
                Button { page.send(.lifecycle(.restart, machine.name)) } label: { label("Restart", "arrow.clockwise", compact: compact) }
                    .buttonStyle(.castle(.secondary)).disabled(busy).accessibilityIdentifier("machines-restart")
            } else {
                // While a stop runs, Start stays pressable: it is queued and runs when the stop ends.
                Button { page.send(.lifecycle(.start, machine.name)) } label: { label("Start", "play.fill", compact: compact) }
                    .buttonStyle(.castle(.primary)).disabled(busy && !page.state.canQueueStart(machine.name) && page.state.queued[machine.name] == nil).accessibilityIdentifier("machines-start")
            }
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
