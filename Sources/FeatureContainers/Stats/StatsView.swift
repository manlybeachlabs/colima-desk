import CastleDesign
import Charts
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
                StatsCard(id: "cpu", title: "CPU", value: latest.map { StatsText.cpu($0.cpuPercent) } ?? "–", series: [.init("CPU", points.map { ($0.time, $0.cpuPercent) }, .accent)],
                          unit: "%", minimumTop: 100)
                StatsCard(id: "memory", title: "Memory", value: latest.map { StatsText.memory(used: $0.memoryBytes, limit: $0.memoryLimitBytes) } ?? "–",
                          series: [.init("Memory", points.map { ($0.time, StatsText.memoryShare(used: $0.memoryBytes, limit: $0.memoryLimitBytes)) }, .accent)],
                          unit: "% of limit", fixedTop: 100)
                StatsCard(id: "network", title: "Network", value: latest.map(StatsText.network) ?? "–",
                          series: [.init("Receive", points.map { ($0.time, $0.receiveRate) }, .accent), .init("Send", points.map { ($0.time, $0.sendRate) }, .orange)],
                          unit: "B/s", minimumTop: 1_000, isSpeed: true)
                StatsCard(id: "disk", title: "Disk I/O", value: latest.map(StatsText.disk) ?? "–",
                          series: [.init("Read", points.map { ($0.time, $0.readRate) }, .accent), .init("Write", points.map { ($0.time, $0.writeRate) }, .orange)],
                          unit: "B/s", minimumTop: 1_000, isSpeed: true)
            }
        }
    }
}

struct StatsSeries: Identifiable {
    enum Tone { case accent, orange }
    let name: String
    let values: [(Date, Double)]
    let tone: Tone
    var id: String { name }
    init(_ name: String, _ values: [(Date, Double)], _ tone: Tone) { self.name = name; self.values = values; self.tone = tone }
}

/// One card: title, the current value, a chart of the window, a legend when there are two lines.
struct StatsCard: View {
    @Environment(\.palette) private var p
    let id: String
    let title: String
    let value: String
    let series: [StatsSeries]
    let unit: String
    var minimumTop: Double = 0
    var fixedTop: Double?
    var isSpeed = false

    private func color(_ tone: StatsSeries.Tone) -> Color { tone == .accent ? p.accent : p.orange }
    private var newest: Date { series.flatMap { $0.values.map(\.0) }.max() ?? Date() }
    private var top: Double {
        if let fixedTop { return fixedTop }
        return max(minimumTop, (series.flatMap { $0.values.map(\.1) }.max() ?? 0) * 1.15)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).font(.castle(.body, .semibold)).foregroundStyle(p.text)
                Spacer(minLength: CastleSpace.xs)
                if series.count > 1 {
                    ForEach(series) { line in
                        HStack(spacing: 4) { StatusDot(line.tone == .accent ? .accent : .orange, size: 6); Text(line.name).font(.castle(.caption)).foregroundStyle(p.text2) }
                    }
                }
            }
            Text(value).font(.castle(.callout, .medium)).monospacedDigit().foregroundStyle(p.text).lineLimit(1).minimumScaleFactor(0.8)
                .accessibilityIdentifier("containers-stats-\(id)-value")
            chart.frame(height: 110).padding(.top, CastleSpace.s)
        }
        .padding(CastleSpace.m)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background { CardBackground() }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(title), last 2 minutes, now \(value)")
        .accessibilityIdentifier("containers-stats-\(id)")
    }

    private var chart: some View {
        let end = newest
        return Chart {
            ForEach(series) { line in
                ForEach(Array(line.values.enumerated()), id: \.offset) { _, point in
                    let x = point.0.timeIntervalSince(end)
                    AreaMark(x: .value("Seconds", x), y: .value(line.name, point.1), series: .value("Line", "\(line.name) area"))
                        .foregroundStyle(color(line.tone).opacity(0.12))
                    LineMark(x: .value("Seconds", x), y: .value(line.name, point.1), series: .value("Line", line.name))
                        .foregroundStyle(color(line.tone)).lineStyle(StrokeStyle(lineWidth: 1.5)).interpolationMethod(.monotone)
                }
            }
        }
        .chartXScale(domain: -StatsMath.windowSeconds...0)
        .chartYScale(domain: 0...top)
        .chartPlotStyle { $0.clipped() }
        .chartXAxis {
            AxisMarks(values: [-120, -60, 0]) { value in
                AxisGridLine().foregroundStyle(p.sep)
                AxisValueLabel { if let v = value.as(Double.self) { Text(v == 0 ? "now" : "\(Int(-v / 60)) min").font(.castle(.caption)).foregroundStyle(p.text3) } }
            }
        }
        .chartYAxis {
            AxisMarks(position: .trailing, values: .automatic(desiredCount: 3)) { value in
                AxisGridLine().foregroundStyle(p.sep)
                AxisValueLabel { if let v = value.as(Double.self) { Text(axisLabel(v)).font(.castle(.caption)).foregroundStyle(p.text3) } }
            }
        }
        .accessibilityHidden(true)
    }

    private func axisLabel(_ v: Double) -> String {
        isSpeed ? StatsText.speed(v) : "\(PlainSize.number(v, fractionDigits: 0)) %"
    }
}
