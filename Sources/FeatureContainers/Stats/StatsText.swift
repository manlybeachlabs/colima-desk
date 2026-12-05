import CastleDesign
import Foundation

/// The words of the Stats tab's figures, one place so the cards, the spoken labels and the tests agree.
public enum StatsText {
    public static func cpu(_ percent: Double) -> String { "\(PlainSize.number(percent, fractionDigits: 1)) %" }

    public static func memory(used: Int64, limit: Int64) -> String {
        limit > 0 ? "\(PlainSize.memory(used)) of \(PlainSize.memory(limit))" : PlainSize.memory(used)
    }

    /// Memory use as a share of the limit, 0 to 100.
    public static func memoryShare(used: Int64, limit: Int64) -> Double {
        limit > 0 ? min(100, Double(used) / Double(limit) * 100) : 0
    }

    public static func speed(_ bytesPerSecond: Double) -> String {
        bytesPerSecond < 1 ? "0 KB/s" : PlainSize.speed(bytesPerSecond)
    }

    public static func network(_ point: StatsPoint) -> String { "↓ \(speed(point.receiveRate))  ↑ \(speed(point.sendRate))" }
    public static func disk(_ point: StatsPoint) -> String { "R \(speed(point.readRate))  W \(speed(point.writeRate))" }

    public static func members(_ count: Int) -> String { count == 1 ? "1 container summed" : "\(count) containers summed" }

    public static let waiting = "Waiting for the first reading"
    public static let notRunningTitle = "This container is not running"
    public static let notRunningSentence = "Start it to see CPU, memory, network and disk activity."
    public static let groupNotRunningSentence = "Start a member to see the group's CPU, memory, network and disk activity."
}
