import Foundation

/// One reading of the process that runs a machine on the Mac: Lima's host agent (with the `vz` driver the VM runs inside it; its pid is in
/// `<LIMA_HOME>/colima[-<profile>]/ha.pid`). CPU time and the wall clock are running totals: two readings give the CPU share between them.
public struct MachineProcessSample: Equatable, Hashable, Codable, Sendable {
    public var pid: Int32
    /// User plus system CPU time of the process so far, in nanoseconds.
    public var cpuTimeNanos: UInt64
    /// The process's memory as Activity Monitor's Memory column counts it (physical footprint), in bytes.
    public var memoryBytes: Int64
    /// A monotonic clock at the reading, in nanoseconds.
    public var wallNanos: UInt64

    public init(pid: Int32, cpuTimeNanos: UInt64, memoryBytes: Int64, wallNanos: UInt64) {
        self.pid = pid
        self.cpuTimeNanos = cpuTimeNanos
        self.memoryBytes = memoryBytes
        self.wallNanos = wallNanos
    }
}

/// One point of the machine Stats tab's charts.
public struct MachineStatsPoint: Equatable, Hashable, Sendable {
    public var time: Date
    /// CPU of the machine's process on the Mac, Activity Monitor's way: 100 % is one full core.
    public var cpuPercent: Double
    public var memoryBytes: Int64
    public init(time: Date, cpuPercent: Double, memoryBytes: Int64) {
        self.time = time
        self.cpuPercent = cpuPercent
        self.memoryBytes = memoryBytes
    }
}

public enum MachineStatsMath {
    /// The charts' window: the last five minutes.
    public static let windowSeconds: TimeInterval = 300

    /// The CPU share between two readings of the same process, 100 % per full core; nil when they cannot be compared (another process, no time passed,
    /// a counter that went back).
    public static func cpuPercent(from old: MachineProcessSample, to new: MachineProcessSample) -> Double? {
        guard old.pid == new.pid, new.wallNanos > old.wallNanos, new.cpuTimeNanos >= old.cpuTimeNanos else { return nil }
        return Double(new.cpuTimeNanos - old.cpuTimeNanos) / Double(new.wallNanos - old.wallNanos) * 100
    }

    /// Appends `point` and drops the points older than the window.
    public static func appending(_ point: MachineStatsPoint, to points: [MachineStatsPoint]) -> [MachineStatsPoint] {
        let oldest = point.time.addingTimeInterval(-windowSeconds)
        return (points + [point]).filter { $0.time >= oldest }
    }
}
