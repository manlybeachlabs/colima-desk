import Charts
import SwiftUI

/// One line of a `StatsCard`: its name, its points (time, value) and its colour.
public struct StatsSeries: Identifiable {
    public enum Tone: Sendable { case accent, orange }
    public let name: String
    public let values: [(Date, Double)]
    public let tone: Tone
    public var id: String { name }
    public init(_ name: String, _ values: [(Date, Double)], _ tone: Tone) { self.name = name; self.values = values; self.tone = tone }
}

/// One stats card (the container and machine Stats tabs): title, the current value, a chart of the window, a legend when there are two lines.
/// Accessibility ids: `<idPrefix>-<id>` for the card and `<idPrefix>-<id>-value` for its value.
public struct StatsCard: View {
    @Environment(\.palette) private var p
    let idPrefix: String
    let id: String
    let title: String
    let value: String
    let series: [StatsSeries]
    var minimumTop: Double
    var fixedTop: Double?
    var windowSeconds: TimeInterval
    var axisLabel: (Double) -> String

    public init(idPrefix: String, id: String, title: String, value: String, series: [StatsSeries], minimumTop: Double = 0, fixedTop: Double? = nil,
                windowSeconds: TimeInterval = 120, axisLabel: @escaping (Double) -> String = StatsCard.percentLabel) {
        self.idPrefix = idPrefix
        self.id = id
        self.title = title
        self.value = value
        self.series = series
        self.minimumTop = minimumTop
        self.fixedTop = fixedTop
        self.windowSeconds = windowSeconds
        self.axisLabel = axisLabel
    }

    /// `42 %`.
    public nonisolated static func percentLabel(_ v: Double) -> String { "\(PlainSize.number(v, fractionDigits: 0)) %" }

    /// "last 2 minutes" for the window.
    public nonisolated static func windowWords(_ seconds: TimeInterval) -> String {
        let minutes = Int((seconds / 60).rounded())
        return minutes == 1 ? "last minute" : "last \(minutes) minutes"
    }

    /// The time under a chart: "now" at the right edge, "5 min" before it.
    public nonisolated static func timeLabel(_ seconds: Double) -> String { seconds == 0 ? "now" : "\(Int(-seconds / 60)) min" }

    /// Where a time label hangs from its mark: the right edge's "now" ends at the edge and the left edge's label starts at it, so neither is
    /// cut by the plot's edge (a centred "now" lost its "w" on the machine Stats tab); the ones between are centred.
    public nonisolated static func timeLabelAnchor(_ seconds: Double, window: TimeInterval) -> UnitPoint {
        if seconds >= 0 { return .topTrailing }
        if seconds <= -window { return .topLeading }
        return .top
    }

    private func color(_ tone: StatsSeries.Tone) -> Color { tone == .accent ? p.accent : p.orange }
    private var newest: Date { series.flatMap { $0.values.map(\.0) }.max() ?? Date() }
    private var top: Double {
        if let fixedTop { return fixedTop }
        return max(minimumTop, (series.flatMap { $0.values.map(\.1) }.max() ?? 0) * 1.15)
    }

    public var body: some View {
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
                .accessibilityIdentifier("\(idPrefix)-\(id)-value")
            chart.frame(height: 110).padding(.top, CastleSpace.s)
        }
        .padding(CastleSpace.m)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background { CardBackground() }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(title), \(Self.windowWords(windowSeconds)), now \(value)")
        .accessibilityIdentifier("\(idPrefix)-\(id)")
    }

    private var axisMarks: [Double] {
        let half = (windowSeconds / 2 / 60).rounded() * 60
        return half > 0 && half < windowSeconds ? [-windowSeconds, -half, 0] : [-windowSeconds, 0]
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
        .chartXScale(domain: -windowSeconds...0)
        .chartYScale(domain: 0...top)
        .chartPlotStyle { $0.clipped() }
        .chartXAxis {
            AxisMarks(values: axisMarks) { value in
                let v = value.as(Double.self) ?? 0
                AxisGridLine().foregroundStyle(p.sep)
                AxisValueLabel(anchor: Self.timeLabelAnchor(v, window: windowSeconds)) {
                    Text(Self.timeLabel(v)).font(.castle(.caption)).foregroundStyle(p.text3)
                }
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
}
