import DeskKit
import Foundation

/// What the Stats tab charts: one container, or a group (a compose project) whose members are summed.
public enum StatsTarget: Equatable, Sendable {
    case container(id: String, name: String)
    case group(name: String, ids: [String])

    public var title: String {
        switch self {
        case .container(_, let name), .group(let name, _): name
        }
    }

    public var ids: Set<String> {
        switch self {
        case .container(let id, _): [id]
        case .group(_, let ids): Set(ids)
        }
    }

    public var isGroup: Bool {
        if case .group = self { return true }
        return false
    }
}

/// One point of the charts: the figures at one reading, speeds already worked out from the growing totals.
public struct StatsPoint: Equatable, Identifiable, Sendable {
    public var time: Date
    public var cpuPercent: Double
    public var memoryBytes: Int64
    public var memoryLimitBytes: Int64
    public var receiveRate: Double
    public var sendRate: Double
    public var readRate: Double
    public var writeRate: Double
    public var id: Date { time }
}

/// The growing totals of one reading, kept to work out the speed at the next one.
public struct StatsTotals: Equatable, Sendable {
    public var time: Date
    public var received: Int64
    public var sent: Int64
    public var read: Int64
    public var written: Int64
}

/// Pure rules of the Stats tab: summing members, speeds from totals, the two-minute window.
public enum StatsMath {
    /// The charts show this many seconds.
    public static let windowSeconds: TimeInterval = 120

    /// One tick of readings summed into one reading (a single container is a list of one).
    public static func sum(_ readings: [ContainerStats]) -> (point: StatsPoint, totals: StatsTotals)? {
        guard let time = readings.map(\.time).max() else { return nil }
        let totals = StatsTotals(time: time, received: readings.reduce(0) { $0 + $1.networkRxBytes }, sent: readings.reduce(0) { $0 + $1.networkTxBytes },
                                 read: readings.reduce(0) { $0 + $1.blockReadBytes }, written: readings.reduce(0) { $0 + $1.blockWriteBytes })
        let point = StatsPoint(time: time, cpuPercent: readings.reduce(0) { $0 + $1.cpuPercent }, memoryBytes: readings.reduce(0) { $0 + $1.memoryBytes },
                               memoryLimitBytes: readings.reduce(0) { $0 + $1.memoryLimitBytes }, receiveRate: 0, sendRate: 0, readRate: 0, writeRate: 0)
        return (point, totals)
    }

    /// Bytes per second between two totals; a total that went down (restart, a member left the group) is 0.
    public static func rate(from old: Int64, to new: Int64, seconds: TimeInterval) -> Double {
        guard seconds > 0 else { return 0 }
        return Double(max(0, new - old)) / seconds
    }

    /// Adds a reading to the series: works out the speeds against `previous` and drops points older than the window.
    public static func append(_ readings: [ContainerStats], to points: inout [StatsPoint], previous: inout StatsTotals?) {
        guard var (point, totals) = sum(readings) else { return }
        if let old = previous {
            let seconds = totals.time.timeIntervalSince(old.time)
            guard seconds > 0 else { return }
            point.receiveRate = rate(from: old.received, to: totals.received, seconds: seconds)
            point.sendRate = rate(from: old.sent, to: totals.sent, seconds: seconds)
            point.readRate = rate(from: old.read, to: totals.read, seconds: seconds)
            point.writeRate = rate(from: old.written, to: totals.written, seconds: seconds)
        }
        points.append(point)
        previous = totals
        let oldest = totals.time.addingTimeInterval(-windowSeconds)
        points.removeAll { $0.time < oldest }
    }
}
