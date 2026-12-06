import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The words and numbers of the Stats tab (plain functions, so tests read the same text the view shows).
public enum MachineStatsText {
    public static func notRunning(_ name: String) -> String { "Start \(name) to see its usage" }
    public static let waiting = "Reading the machine's usage…"
    public static let processHeading = "Machine process on your Mac"
    public static let insideHeading = "Inside the machine"
    public static func cpu(_ percent: Double?) -> String { percent.map { "\(PlainSize.number($0, fractionDigits: 1)) %" } ?? "–" }
    /// Memory in use: "48 MB", "1.5 GB" (never "0 GB" for the machine's process, PlainSize.memoryInUse).
    public static func memory(_ bytes: Int64?) -> String { bytes.map { PlainSize.memoryInUse($0) } ?? "–" }
    public static func used(_ used: Int64, of total: Int64) -> String { "\(PlainSize.memoryInUse(used)) of \(PlainSize.memory(total))" }
    public static func memoryAxis(_ bytes: Double) -> String { PlainSize.memoryInUse(Int64(max(0, bytes))) }
    public static func share(_ used: Int64, of total: Int64) -> Double { total > 0 ? min(1, max(0, Double(used) / Double(total))) : 0 }
}

/// The Stats tab: the machine's process on the Mac (CPU and memory over the last five minutes, the chart style of the container Stats tab), and
/// inside the machine its disk and memory in use (read less often over `colima ssh`). A stopped machine shows one calm line with Start.
struct MachineStatsView: View {
    let store: StoreOf<MachineDetailFeature>
    let page: StoreOf<MachinesFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.gapBetweenGroups) {
            if store.machine.status != .running {
                NoticeBox(tint: .gray) {
                    HStack {
                        Text(MachineStatsText.notRunning(store.machine.name)).font(.castle(.body)).foregroundStyle(p.text2)
                            .accessibilityIdentifier("machines-stats-notrunning")
                        Spacer()
                        Button { page.send(.lifecycle(.start, store.machine.name)) } label: { IconLabel("Start", symbol: "play.fill") }
                            .buttonStyle(.castle(.secondary, size: .small))
                            .disabled(page.busy.contains(store.machine.name) || store.machine.status.isBusy)
                            .accessibilityIdentifier("machines-stats-start")
                    }
                }
            } else {
                if let error = store.statsError {
                    Text(Sentences.join(error.message, error.recovery)).font(.castle(.body)).foregroundStyle(p.text2)
                        .accessibilityIdentifier("machines-stats-error")
                }
                if store.lastProcess == nil, store.statsError == nil {
                    HStack(spacing: CastleSpace.s) {
                        IndeterminateMeter().frame(width: 120)
                        Text(MachineStatsText.waiting).font(.castle(.body)).foregroundStyle(p.text2)
                    }
                    .accessibilityIdentifier("machines-stats-loading")
                } else if store.lastProcess != nil {
                    process
                }
                if let usage = store.usage { inside(usage) }
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-stats")
    }

    private var process: some View {
        let points = store.statsPoints
        let columns = [GridItem(.flexible(), spacing: CastleSpace.m), GridItem(.flexible(), spacing: CastleSpace.m)]
        return VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text(MachineStatsText.processHeading).font(.castle(.caption, .semibold)).foregroundStyle(p.text2).padding(.leading, CastleSpace.xs)
                .accessibilityIdentifier("machines-stats-process-heading")
            LazyVGrid(columns: columns, spacing: CastleSpace.m) {
                StatsCard(idPrefix: "machines-stats", id: "cpu", title: "CPU", value: MachineStatsText.cpu(store.processCPU),
                          series: [.init("CPU", points.map { ($0.time, $0.cpuPercent) }, .accent)], minimumTop: 100,
                          windowSeconds: MachineStatsMath.windowSeconds)
                StatsCard(idPrefix: "machines-stats", id: "memory", title: "Memory", value: MachineStatsText.memory(store.processMemory),
                          series: [.init("Memory", points.map { ($0.time, Double($0.memoryBytes)) }, .accent)], minimumTop: Double(512 << 20),
                          windowSeconds: MachineStatsMath.windowSeconds, axisLabel: MachineStatsText.memoryAxis)
            }
        }
    }

    private func inside(_ usage: VMUsage) -> some View {
        FormGroup(MachineStatsText.insideHeading) {
            FormRow("Disk", divider: true, labelWidth: 150) { meter("disk", usage.diskUsedBytes, usage.diskTotalBytes) }
            FormRow("Memory", divider: false, labelWidth: 150) { meter("memory", usage.memoryUsedBytes, usage.memoryTotalBytes) }
        }
    }

    private func meter(_ id: String, _ used: Int64, _ total: Int64) -> some View {
        HStack(spacing: CastleSpace.s) {
            Meter(MachineStatsText.share(used, of: total)).frame(width: 160).accessibilityHidden(true)
            Text(MachineStatsText.used(used, of: total)).font(.castle(.body)).monospacedDigit().foregroundStyle(p.text2)
                .accessibilityIdentifier("machines-stats-inside-\(id)")
        }
    }
}
