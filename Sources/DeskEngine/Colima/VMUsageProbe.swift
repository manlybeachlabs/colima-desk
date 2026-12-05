// Copyright (c) 2026 Miro Hudak. MIT License. Adapted from colima-desktop (ColimaOutputParser, VMUsageProbe) for Colima Desk.
import DeskKit
import Foundation

/// Reads resource use inside the VM over `colima ssh`.
public enum VMUsageProbe {
    static let separator = "@@"

    /// The shell script run in the VM (`/proc` and POSIX `df` print stable formats). Disk: the data disk under `/var/lib/docker` (the machine's disk setting); the root disk is the fallback.
    public static let script = [
        "cat /proc/loadavg", "echo \(separator)",
        "nproc", "echo \(separator)",
        "cat /proc/meminfo", "echo \(separator)",
        "df -P -B1 /var/lib/docker 2>/dev/null || df -P -B1 /", "echo \(separator)",
        "cat /proc/uptime",
    ].joined(separator: "; ")

    public static func parse(_ output: String) throws -> VMUsage {
        let sections = output.components(separatedBy: "\n")
            .split(whereSeparator: { $0.trimmingCharacters(in: .whitespaces) == separator })
            .map { Array($0) }
        guard sections.count >= 4 else { throw invalid() }
        let load = (sections[0].first ?? "").split(separator: " ")
        guard let one = load.first.flatMap({ Double($0) }) else { throw invalid() }
        guard let cpus = Int((sections[1].first ?? "").trimmingCharacters(in: .whitespaces)), cpus > 0 else { throw invalid() }
        let mem = parseMemInfo(sections[2])
        guard let total = mem["MemTotal"], let available = mem["MemAvailable"] else { throw invalid() }
        let disk = parseDf(sections[3])
        let uptime = sections.count > 4 ? (sections[4].first?.split(separator: " ").first.flatMap { Double($0) } ?? 0) : 0
        return VMUsage(cpuPercent: min(100, max(0, one / Double(cpus) * 100)), memoryUsedBytes: total - available, memoryTotalBytes: total,
                       diskUsedBytes: disk?.used ?? 0, diskTotalBytes: disk?.total ?? 0, uptimeSeconds: Int(uptime))
    }

    static func parseMemInfo(_ lines: [String]) -> [String: Int64] {
        var result: [String: Int64] = [:]
        for line in lines {
            let parts = line.split(separator: ":", maxSplits: 1)
            guard parts.count == 2 else { continue }
            let values = parts[1].split(separator: " ")
            guard let value = values.first.flatMap({ Int64($0) }) else { continue }
            result[String(parts[0])] = value * (values.dropFirst().first == "kB" ? 1024 : 1)
        }
        return result
    }

    /// The first data row of POSIX `df -P -B1` (the header is skipped).
    static func parseDf(_ lines: [String]) -> (total: Int64, used: Int64)? {
        for line in lines {
            let fields = line.split(separator: " ", omittingEmptySubsequences: true)
            if fields.count >= 6, let total = Int64(fields[1]), let used = Int64(fields[2]) { return (total, used) }
        }
        return nil
    }

    private static func invalid() -> DeskError {
        DeskError(.commandFailed, "The machine's usage could not be read", recovery: "Try again in a moment")
    }
}
