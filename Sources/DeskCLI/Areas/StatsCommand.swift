import ArgumentParser
import DeskKit
import Foundation

/// `cdesk stats [container]`: one measurement of a container, or of every running container of a machine with a total row.
/// The first sample of a stream has no earlier reading, so the second one is printed (like `docker stats --no-stream`).
@available(macOS 26, *)
public struct StatsCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "stats",
        abstract: "Live resource use of containers and machines.",
        discussion: "With a container name or id: CPU, memory, network and block I/O of that container. Without: every running container and a total."
    )

    @OptionGroup public var global: GlobalOptions

    @Argument(help: "Container name or id. Leave out for every running container.")
    public var container: String?

    @Option(name: [.short, .long], help: "The machine.")
    public var machine = "default"

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            let clients = CLIRuntime.make()
            var report = StatsReport(samples: [], total: nil)
            if let container {
                var seen = 0
                for try await sample in clients.stats.container(machine, container) {
                    seen += 1
                    if seen == 2 { report.samples = [sample]; break }
                }
            } else {
                var seen = 0
                for try await tick in clients.stats.all(machine) {
                    seen += 1
                    if seen == 2 { report.samples = tick; report.total = StatsFormat.total(tick); break }
                }
            }
            guard !report.samples.isEmpty || container == nil else {
                throw DeskError(.containerNotFound, "No stats for \(container ?? "")", recovery: "Is the container running?")
            }
            let names = Dictionary(uniqueKeysWithValues: ((try? await clients.containers.list(machine)) ?? []).map { ($0.id, $0.name) })
            Output.print(report, global) { StatsFormat.table(report, names: names) }
        }
    }
}

struct StatsReport: Codable, Equatable {
    var samples: [ContainerStats]
    var total: ContainerStats?
}

enum StatsFormat {
    static func total(_ samples: [ContainerStats]) -> ContainerStats {
        ContainerStats(
            containerID: "total", time: samples.map(\.time).max() ?? Date(), cpuPercent: samples.reduce(0) { $0 + $1.cpuPercent },
            memoryBytes: samples.reduce(0) { $0 + $1.memoryBytes }, memoryLimitBytes: samples.reduce(0) { $0 + $1.memoryLimitBytes },
            networkRxBytes: samples.reduce(0) { $0 + $1.networkRxBytes }, networkTxBytes: samples.reduce(0) { $0 + $1.networkTxBytes },
            blockReadBytes: samples.reduce(0) { $0 + $1.blockReadBytes }, blockWriteBytes: samples.reduce(0) { $0 + $1.blockWriteBytes },
            pids: samples.reduce(0) { $0 + $1.pids }
        )
    }

    static func bytes(_ value: Int64) -> String {
        let units = ["B", "KB", "MB", "GB", "TB"]
        var number = Double(value)
        var unit = 0
        while number >= 1000, unit < units.count - 1 { number /= 1000; unit += 1 }
        return unit == 0 ? "\(value) B" : String(format: "%.1f %@", number, units[unit])
    }

    static func table(_ report: StatsReport, names: [String: String]) -> String {
        func row(_ s: ContainerStats, label: String) -> [String] {
            let memory = s.memoryLimitBytes > 0 ? "\(bytes(s.memoryBytes)) / \(bytes(s.memoryLimitBytes))" : bytes(s.memoryBytes)
            return [label, String(format: "%.1f%%", s.cpuPercent), memory, "\(bytes(s.networkRxBytes)) / \(bytes(s.networkTxBytes))",
                    "\(bytes(s.blockReadBytes)) / \(bytes(s.blockWriteBytes))", String(s.pids)]
        }
        var rows = report.samples.map { row($0, label: names[$0.containerID] ?? String($0.containerID.prefix(12))) }
        if let total = report.total { rows.append(row(total, label: "total")) }
        return Output.table(["NAME", "CPU", "MEMORY", "NET RX / TX", "BLOCK R / W", "PIDS"], rows)
    }
}
