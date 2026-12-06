import DeskKit
import Foundation

/// The figures of one row in the table.
public struct MonitorFigures: Equatable, Sendable {
    /// Percent; a machine's is of all its CPUs, a container's is of one CPU.
    public var cpu: Double
    public var memoryBytes: Int64
    /// Memory the row may use (machine memory, container limit); 0 when unknown.
    public var memoryLimitBytes: Int64
    public var networkBytesPerSecond: Double
    public var diskBytesPerSecond: Double

    public init(cpu: Double = 0, memoryBytes: Int64 = 0, memoryLimitBytes: Int64 = 0, networkBytesPerSecond: Double = 0, diskBytesPerSecond: Double = 0) {
        self.cpu = cpu
        self.memoryBytes = memoryBytes
        self.memoryLimitBytes = memoryLimitBytes
        self.networkBytesPerSecond = networkBytesPerSecond
        self.diskBytesPerSecond = diskBytesPerSecond
    }
}

/// A column of the table.
public enum MonitorColumn: String, Equatable, Sendable, CaseIterable {
    case name, cpu, memory, network, disk

    public var title: String {
        switch self {
        case .name: "Name"
        case .cpu: "CPU"
        case .memory: "Memory"
        case .network: "Network"
        case .disk: "Disk"
        }
    }
}

public struct MonitorSort: Equatable, Sendable {
    public var column: MonitorColumn
    public var ascending: Bool
    public init(column: MonitorColumn, ascending: Bool) {
        self.column = column
        self.ascending = ascending
    }
}

/// A container row under its machine.
public struct MonitorContainerRow: Identifiable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var figures: MonitorFigures
    public init(id: String, name: String, figures: MonitorFigures) {
        self.id = id
        self.name = name
        self.figures = figures
    }
}

/// A machine row with its running containers.
public struct MonitorMachineRow: Identifiable, Equatable, Sendable {
    public var machine: Machine
    /// nil while stopped or before the first sample.
    public var figures: MonitorFigures?
    public var containers: [MonitorContainerRow]
    public var id: String { machine.name }
    public init(machine: Machine, figures: MonitorFigures? = nil, containers: [MonitorContainerRow] = []) {
        self.machine = machine
        self.figures = figures
        self.containers = containers
    }
}

/// The line under the table.
public struct MonitorTotals: Equatable, Sendable {
    public var machines = 0
    public var containers = 0
    /// Percent of all CPUs of the running machines.
    public var cpu = 0.0
    public var memoryBytes: Int64 = 0
    public var memoryLimitBytes: Int64 = 0
    public var networkBytesPerSecond = 0.0
    public var diskBytesPerSecond = 0.0
}

/// A row as the view draws it, in order.
public struct MonitorRowID: Equatable, Hashable, Sendable {
    public static func machine(_ name: String) -> String { "m:\(name)" }
    public static func container(machine: String, id: String) -> String { "c:\(machine)/\(id)" }
}

enum MonitorMath {
    /// Rate of a counter between two samples; 0 for the first sample or a counter that went back.
    static func rate(_ now: Int64, _ before: Int64?, seconds: Double) -> Double {
        guard let before, now >= before, seconds > 0 else { return 0 }
        return Double(now - before) / seconds
    }

    static func figures(_ now: ContainerStats, before: ContainerStats?) -> MonitorFigures {
        let seconds = before.map { now.time.timeIntervalSince($0.time) } ?? 0
        let net = rate(now.networkRxBytes + now.networkTxBytes, before.map { $0.networkRxBytes + $0.networkTxBytes }, seconds: seconds)
        let disk = rate(now.blockReadBytes + now.blockWriteBytes, before.map { $0.blockReadBytes + $0.blockWriteBytes }, seconds: seconds)
        return MonitorFigures(cpu: now.cpuPercent, memoryBytes: now.memoryBytes, memoryLimitBytes: now.memoryLimitBytes, networkBytesPerSecond: net, diskBytesPerSecond: disk)
    }

    static func value(_ figures: MonitorFigures?, _ column: MonitorColumn) -> Double {
        guard let figures else { return -1 }
        switch column {
        case .name: return 0
        case .cpu: return figures.cpu
        case .memory: return Double(figures.memoryBytes)
        case .network: return figures.networkBytesPerSecond
        case .disk: return figures.diskBytesPerSecond
        }
    }

    static func ordered<T>(_ items: [T], sort: MonitorSort?, name: (T) -> String, figures: (T) -> MonitorFigures?) -> [T] {
        guard let sort else { return items.sorted { name($0).localizedStandardCompare(name($1)) == .orderedAscending } }
        return items.sorted { a, b in
            if sort.column == .name {
                let order = name(a).localizedStandardCompare(name(b))
                return sort.ascending ? order == .orderedAscending : order == .orderedDescending
            }
            let x = value(figures(a), sort.column), y = value(figures(b), sort.column)
            if x == y { return name(a).localizedStandardCompare(name(b)) == .orderedAscending }
            return sort.ascending ? x < y : x > y
        }
    }
}

/// How often the figures change on screen (OrbStack's Update Frequency menu): the streams sample about once a second, the page shows
/// one sample per machine each period.
public enum MonitorFrequency: Int, CaseIterable, Equatable, Sendable {
    case everySecond = 1, everyTwoSeconds = 2, everyFiveSeconds = 5

    public var title: String {
        switch self {
        case .everySecond: "Every Second"
        case .everyTwoSeconds: "Every 2 Seconds"
        case .everyFiveSeconds: "Every 5 Seconds"
        }
    }

    public var seconds: TimeInterval { TimeInterval(rawValue) }

    /// A sample that comes `elapsed` seconds after the last one shown is shown (a quarter second early counts: the streams drift).
    /// Every second shows every sample.
    public func shows(elapsed: TimeInterval?) -> Bool {
        guard self != .everySecond, let elapsed else { return true }
        return elapsed >= seconds - 0.25
    }
}

/// What Stop acts on: a running machine or a running container (the selected row).
public enum MonitorStopTarget: Equatable, Sendable {
    case machine(String)
    case container(machine: String, id: String, name: String)

    public var name: String {
        switch self {
        case let .machine(name): name
        case let .container(_, _, name): name
        }
    }
}
