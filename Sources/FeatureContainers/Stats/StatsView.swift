import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Stats tab: four cards (CPU, Memory, Network, Disk I/O), each with its current value and a chart of the last two minutes.
public struct StatsView: View {
    let store: StoreOf<StatsFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<StatsFeature>) { self.store = store }

    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            header
            content
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("containers-stats")
        .onAppear { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
            VStack(alignment: .leading, spacing: 2) {
                Text(store.target.title).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                    .accessibilityIdentifier("containers-stats-title")
                Text(subtitle).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).accessibilityIdentifier("containers-stats-subtitle")
            }
            Spacer(minLength: CastleSpace.m)
            if store.phase == .live || store.phase == .loading || store.phase == .paused {
                Button(store.phase == .paused ? "Resume" : "Pause") { store.send(.togglePause) }
                    .buttonStyle(.castle(.secondary)).accessibilityIdentifier("containers-stats-pause")
            }
        }
    }

    private var subtitle: String {
        switch store.phase {
        case .paused: "Paused · last 2 minutes"
        case .live: store.target.isGroup ? "Last 2 minutes · \(StatsText.members(store.memberCount))" : "Last 2 minutes"
        case .loading, .idle: StatsText.waiting
        case .notRunning: "Not running"
        case .failed: "Could not read"
        }
    }

    @ViewBuilder private var content: some View {
        switch store.phase {
        case .idle, .loading where store.latest == nil:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text(StatsText.waiting).font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityIdentifier("containers-stats-loading")
        case .notRunning:
            EmptyListView(title: StatsText.notRunningTitle, sentence: store.target.isGroup ? StatsText.groupNotRunningSentence : StatsText.notRunningSentence)
                .accessibilityIdentifier("containers-stats-not-running")
        case .failed(let message, let recovery):
            ErrorScreen(title: "Could not read the stats", sentence: Sentences.join(message, recovery), id: "containers-stats-error") { store.send(.retry) }
        default:
            cards
        }
    }

    @ViewBuilder private var cards: some View {
        let points = store.points
        let latest = store.latest
        let columns = [GridItem(.flexible(), spacing: CastleSpace.m), GridItem(.flexible(), spacing: CastleSpace.m)]
        CastleScroll {
            LazyVGrid(columns: columns, spacing: CastleSpace.m) {
                StatsCard(idPrefix: "containers-stats", id: "cpu", title: "CPU", value: latest.map { StatsText.cpu($0.cpuPercent) } ?? "–", series: [.init("CPU", points.map { ($0.time, $0.cpuPercent) }, .accent)],
                          minimumTop: 100, windowSeconds: StatsMath.windowSeconds)
                StatsCard(idPrefix: "containers-stats", id: "memory", title: "Memory", value: latest.map { StatsText.memory(used: $0.memoryBytes, limit: $0.memoryLimitBytes) } ?? "–",
                          series: [.init("Memory", points.map { ($0.time, StatsText.memoryShare(used: $0.memoryBytes, limit: $0.memoryLimitBytes)) }, .accent)],
                          fixedTop: 100, windowSeconds: StatsMath.windowSeconds)
                StatsCard(idPrefix: "containers-stats", id: "network", title: "Network", value: latest.map(StatsText.network) ?? "–",
                          series: [.init("Receive", points.map { ($0.time, $0.receiveRate) }, .accent), .init("Send", points.map { ($0.time, $0.sendRate) }, .orange)],
                          minimumTop: 1_000, windowSeconds: StatsMath.windowSeconds, axisLabel: StatsText.speed)
                StatsCard(idPrefix: "containers-stats", id: "disk", title: "Disk I/O", value: latest.map(StatsText.disk) ?? "–",
                          series: [.init("Read", points.map { ($0.time, $0.readRate) }, .accent), .init("Write", points.map { ($0.time, $0.writeRate) }, .orange)],
                          minimumTop: 1_000, windowSeconds: StatsMath.windowSeconds, axisLabel: StatsText.speed)
            }
        }
    }
}
