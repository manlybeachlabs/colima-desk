import DeskKit
import Foundation

/// Container resource samples from `GET /containers/{id}/stats`.
///
/// The engine streams one JSON object per second. CPU is a percentage of one CPU worked out from two readings:
/// `(Δ container CPU time / Δ machine CPU time) × online CPUs × 100`. The engine puts the earlier reading in `precpu_stats`;
/// when that is empty (the first sample) the last sample of this stream is the baseline, and without either CPU is 0.
public enum DockerStats {
    // MARK: Decoding

    struct Raw: Decodable {
        struct CPU: Decodable {
            struct Usage: Decodable {
                var total_usage: UInt64?
                var percpu_usage: [UInt64]?
            }
            var cpu_usage: Usage?
            var system_cpu_usage: UInt64?
            var online_cpus: Int?
        }
        struct Memory: Decodable {
            var usage: Int64?
            var limit: Int64?
            var stats: [String: Int64]?
        }
        struct Net: Decodable {
            var rx_bytes: Int64?
            var tx_bytes: Int64?
        }
        struct Block: Decodable {
            struct Op: Decodable {
                var op: String?
                var value: Int64?
            }
            var io_service_bytes_recursive: [Op]?
        }
        struct Pids: Decodable { var current: Int? }
        var read: String?
        var id: String?
        var name: String?
        var cpu_stats: CPU?
        var precpu_stats: CPU?
        var memory_stats: Memory?
        var networks: [String: Net]?
        var blkio_stats: Block?
        var pids_stats: Pids?
    }

    /// The CPU counters of one reading.
    struct CPUReading: Equatable, Sendable {
        var container: UInt64
        var system: UInt64
    }

    /// What one sample leaves behind for the next one.
    public struct Baseline: Equatable, Sendable {
        var cpu: CPUReading?
        public init() {}
    }

    /// One JSON object of the engine's stream as a ContainerStats. `baseline` carries the CPU reading to the next call.
    public static func sample(from json: Data, containerID fallbackID: String, baseline: inout Baseline) throws -> ContainerStats {
        let raw: Raw
        do { raw = try JSONDecoder().decode(Raw.self, from: json) } catch {
            throw DeskError(.unknown, "The Docker Engine sent stats that cannot be read")
        }
        let current = reading(raw.cpu_stats)
        var previous = reading(raw.precpu_stats)
        if previous == nil || previous?.container == 0 && previous?.system == 0 { previous = baseline.cpu }
        defer { baseline.cpu = current }

        var cpu = 0.0
        if let current, let previous, current.system > previous.system, current.container >= previous.container {
            let online = raw.cpu_stats?.online_cpus ?? raw.cpu_stats?.cpu_usage?.percpu_usage?.count ?? 1
            cpu = Double(current.container - previous.container) / Double(current.system - previous.system) * Double(max(online, 1)) * 100
        }

        let memory = raw.memory_stats
        let cache = memory?.stats?["total_inactive_file"] ?? memory?.stats?["inactive_file"] ?? 0
        let used = max(0, (memory?.usage ?? 0) - cache)

        let rx = raw.networks?.values.reduce(Int64(0)) { $0 + ($1.rx_bytes ?? 0) } ?? 0
        let tx = raw.networks?.values.reduce(Int64(0)) { $0 + ($1.tx_bytes ?? 0) } ?? 0
        var blockRead: Int64 = 0, blockWrite: Int64 = 0
        for op in raw.blkio_stats?.io_service_bytes_recursive ?? [] {
            switch op.op?.lowercased() {
            case "read": blockRead += op.value ?? 0
            case "write": blockWrite += op.value ?? 0
            default: break
            }
        }
        return ContainerStats(
            containerID: raw.id ?? fallbackID, time: raw.read.flatMap(parseDate) ?? Date(), cpuPercent: (cpu * 100).rounded() / 100,
            memoryBytes: used, memoryLimitBytes: memory?.limit ?? 0, networkRxBytes: rx, networkTxBytes: tx,
            blockReadBytes: blockRead, blockWriteBytes: blockWrite, pids: raw.pids_stats?.current ?? 0
        )
    }

    static func reading(_ cpu: Raw.CPU?) -> CPUReading? {
        guard let total = cpu?.cpu_usage?.total_usage, let system = cpu?.system_cpu_usage else { return nil }
        return CPUReading(container: total, system: system)
    }

    static func parseDate(_ text: String) -> Date? {
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = fractional.date(from: text) { return date }
        return ISO8601DateFormatter().date(from: text)
    }

    // MARK: Streams

    /// Samples of one container until the stream is cancelled (the connection closes with it).
    public static func stream(_ id: String, over transport: any DockerRequesting) -> AsyncThrowingStream<ContainerStats, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let body = try await DockerErrors.map(.container(id)) { try await transport.get("/containers/\(id)/stats", query: ["stream": "true"]) }
                    var baseline = Baseline()
                    var pending = Data()
                    for try await piece in body {
                        pending.append(piece)
                        while let newline = pending.firstIndex(of: 0x0A) {
                            let line = Data(pending[pending.startIndex..<newline])
                            pending.removeSubrange(pending.startIndex...newline)
                            guard !line.allSatisfy({ $0 == 0x20 || $0 == 0x0D }) else { continue }
                            continuation.yield(try sample(from: line, containerID: id, baseline: &baseline))
                        }
                    }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// Samples of several containers, one array per tick (the slowest stream sets the pace).
    public static func all(_ ids: [String], over transport: any DockerRequesting) -> AsyncThrowingStream<[ContainerStats], any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    try await withThrowingTaskGroup(of: Void.self) { group in
                        let board = TickBoard(ids: ids)
                        for id in ids {
                            group.addTask {
                                for try await sample in stream(id, over: transport) {
                                    if let tick = await board.put(id, sample) { continuation.yield(tick) }
                                }
                            }
                        }
                        try await group.waitForAll()
                    }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// The sum of the samples: one row for the whole machine (`containerID` is `total`).
    public static func totals(_ samples: [ContainerStats]) -> ContainerStats {
        ContainerStats(
            containerID: "total", time: samples.map(\.time).max() ?? Date(), cpuPercent: (samples.reduce(0) { $0 + $1.cpuPercent } * 100).rounded() / 100,
            memoryBytes: samples.reduce(0) { $0 + $1.memoryBytes }, memoryLimitBytes: samples.reduce(0) { $0 + $1.memoryLimitBytes },
            networkRxBytes: samples.reduce(0) { $0 + $1.networkRxBytes }, networkTxBytes: samples.reduce(0) { $0 + $1.networkTxBytes },
            blockReadBytes: samples.reduce(0) { $0 + $1.blockReadBytes }, blockWriteBytes: samples.reduce(0) { $0 + $1.blockWriteBytes },
            pids: samples.reduce(0) { $0 + $1.pids }
        )
    }
}

/// Collects the latest sample of each container and emits an array once every container has a newer one.
actor TickBoard {
    private let ids: [String]
    private var latest: [String: ContainerStats] = [:]
    private var fresh: Set<String> = []

    init(ids: [String]) { self.ids = ids }

    func put(_ id: String, _ sample: ContainerStats) -> [ContainerStats]? {
        latest[id] = sample
        fresh.insert(id)
        guard fresh.count == ids.count else { return nil }
        fresh = []
        return ids.compactMap { latest[$0] }
    }
}

/// Docker errors in the words of this feature.
enum DockerErrors {
    enum Subject { case container(String), path(String, in: String), containerAction(String) }

    static func map<T>(_ subject: Subject, _ body: () async throws -> T) async throws -> T {
        do { return try await body() } catch let error as DeskError { throw translate(error, subject) }
    }

    static func translate(_ error: DeskError, _ subject: Subject) -> DeskError {
        let lower = error.message.lowercased()
        switch (error.code, subject) {
        case (.containerNotFound, .containerAction(let id)):
            return DeskError(.containerNotFound, error.message.isEmpty ? "No container named or numbered \(id)" : error.message,
                             recovery: "List the containers to see their names")
        case (.inUse, .containerAction):
            var translated = error
            if lower.contains("paused") { translated.recovery = "Unpause the container first" }
            else if lower.contains("not running") { translated.recovery = "Start the container first" }
            else if lower.contains("running") { translated.recovery = "Stop the container first, or force the removal" }
            else { translated.recovery = "Check the state of the container, then try again" }
            return translated
        case (.containerNotFound, .container(let id)):
            return DeskError(.containerNotFound, "No container named or numbered \(id)", recovery: "List the containers to see their names")
        case (.containerNotFound, .path(let path, let id)):
            if lower.contains("no such container") {
                return DeskError(.containerNotFound, "No container named or numbered \(id)", recovery: "List the containers to see their names")
            }
            return DeskError(.invalidInput, "\(path) was not found in the container", recovery: "Check the path")
        case (.inUse, .container(let id)), (.inUse, .path(_, let id)):
            return DeskError(.commandFailed, "The container \(id) is not running", recovery: "Start the container first")
        default:
            return error
        }
    }
}

/// The stats part of the Docker port, on the engine transport.
public struct DockerStatsAdapter: Sendable {
    let transport: any DockerRequesting

    public init(engine: DockerEngine) { transport = EngineRequester(engine: engine) }
    public init(transport: any DockerRequesting) { self.transport = transport }

    public func stats(_ id: String) -> AsyncThrowingStream<ContainerStats, any Error> { DockerStats.stream(id, over: transport) }
    public func all(_ ids: [String]) -> AsyncThrowingStream<[ContainerStats], any Error> { DockerStats.all(ids, over: transport) }
}
