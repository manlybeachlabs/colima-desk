// Copyright (c) 2026 Miro Hudak. MIT License. Adapted from colima-desktop (ColimaOutputParser, VMUsageProbe) for Colima Desk.
import DeskKit
import Foundation

/// Parses `colima` command output into DeskKit models.
public enum ColimaOutputParser {
    struct ListEntry: Decodable {
        let name: String
        let status: String
        let arch: String?
        let cpus: Int?
        let memory: Int64?
        let disk: Int64?
        let runtime: String?
        let address: String?
        let vmType: String?
        let driver: String?
    }

    struct StatusEntry: Decodable {
        let displayName: String?
        let driver: String?
        let arch: String?
        let runtime: String?
        let mountType: String?
        let dockerSocket: String?
        let kubernetes: Bool?
        let cpu: Int?
        let memory: Int64?
        let disk: Int64?
        let ipAddress: String?

        enum CodingKeys: String, CodingKey {
            case displayName = "display_name"
            case driver, arch, runtime
            case mountType = "mount_type"
            case dockerSocket = "docker_socket"
            case kubernetes, cpu, memory, disk
            case ipAddress = "ip_address"
        }
    }

    /// `colima list --json`: one JSON object per line.
    public static func parseList(_ output: String) throws -> [Machine] {
        let decoder = JSONDecoder()
        return try output.split(whereSeparator: \.isNewline).compactMap { rawLine in
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("{") else { return nil }
            do {
                let entry = try decoder.decode(ListEntry.self, from: Data(line.utf8))
                return Machine(
                    name: entry.name, status: machineStatus(entry.status), arch: entry.arch ?? "", cpus: entry.cpus ?? 0,
                    memoryBytes: entry.memory ?? 0, diskBytes: entry.disk ?? 0,
                    runtime: entry.runtime.flatMap(ContainerRuntime.init(rawValue:)) ?? .docker,
                    vmType: vmType(entry.vmType ?? entry.driver) ?? .vz,
                    address: entry.address.flatMap { $0.isEmpty ? nil : $0 })
            } catch {
                throw DeskError(.commandFailed, "Colima list printed something unexpected", recovery: "Update Colima and try again")
            }
        }
    }

    /// `colima status --json` of a running machine, merged over the machine the list gave (or a fresh one).
    public static func parseStatus(_ output: String, name: String, base: Machine?) throws -> Machine {
        let entry: StatusEntry
        do {
            entry = try JSONDecoder().decode(StatusEntry.self, from: Data(output.utf8))
        } catch {
            throw DeskError(.commandFailed, "Colima status printed something unexpected", recovery: "Update Colima and try again")
        }
        var machine = base ?? Machine(name: name, status: .running)
        machine.status = .running
        if let arch = entry.arch { machine.arch = arch }
        if let cpu = entry.cpu { machine.cpus = cpu }
        if let memory = entry.memory { machine.memoryBytes = memory }
        if let disk = entry.disk { machine.diskBytes = disk }
        if let runtime = entry.runtime.flatMap(ContainerRuntime.init(rawValue:)) { machine.runtime = runtime }
        if let type = vmType(entry.driver) { machine.vmType = type }
        if let mount = entry.mountType.flatMap(MountType.init(rawValue:)) { machine.mountType = mount }
        machine.kubernetes = entry.kubernetes ?? machine.kubernetes
        machine.dockerSocket = socketPath(entry.dockerSocket)
        if let address = entry.ipAddress, !address.isEmpty { machine.address = address }
        return machine
    }

    /// Colima's status words (`Running`, `Stopped`, `Broken`, ...).
    public static func machineStatus(_ word: String) -> MachineStatus {
        switch word.lowercased() {
        case "running": .running
        case "stopped": .stopped
        case "starting": .starting
        case "stopping": .stopping
        default: .error
        }
    }

    /// The VM type from Colima's driver text (`macOS Virtualization.Framework`, `QEMU`, `krunkit`).
    public static func vmType(_ text: String?) -> VMType? {
        guard let text = text?.lowercased(), !text.isEmpty else { return nil }
        if text.contains("virtualization") || text == "vz" { return .vz }
        if text.contains("qemu") { return .qemu }
        if text.contains("krunkit") { return .krunkit }
        return nil
    }

    /// Whether `colima status` or `colima ssh` stderr says the profile is not running (a state, not an error).
    /// Status prints `colima [profile=x] is not running`, ssh prints `colima [profile=x] not running`.
    public static func isNotRunning(stderr: String) -> Bool {
        stderr.contains("not running")
    }

    /// `colima version 0.10.3` → `0.10.3`.
    public static func parseVersion(_ output: String) -> String? {
        guard let first = output.split(whereSeparator: \.isNewline).first else { return nil }
        let prefix = "colima version "
        return first.hasPrefix(prefix) ? String(first.dropFirst(prefix.count)).trimmingCharacters(in: .whitespaces) : nil
    }

    /// The message of a logrus line (`time=… level=info msg="starting colima"`), or the trimmed line without one; nil for blank lines.
    public static func logMessage(_ line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        guard let range = trimmed.range(of: "msg=") else { return stripBrackets(trimmed) }
        let rest = trimmed[range.upperBound...]
        guard rest.first == "\"" else { return String(rest.prefix { $0 != " " }) }
        var message = ""
        var escaped = false
        for character in rest.dropFirst() {
            if escaped { message.append(character); escaped = false } else if character == "\\" { escaped = true } else if character == "\"" { break } else { message.append(character) }
        }
        return message
    }

    /// `INFO[0000] starting colima` → `starting colima`.
    private static func stripBrackets(_ line: String) -> String {
        for level in ["INFO", "WARN", "ERRO", "FATA", "DEBU"] where line.hasPrefix(level + "[") {
            if let close = line.firstIndex(of: "]") { return String(line[line.index(after: close)...]).trimmingCharacters(in: .whitespaces) }
        }
        return line
    }

    /// The most useful error message of stderr: the last fatal or error message, else the last line.
    public static func errorMessage(fromStderr stderr: String) -> String {
        let lines = stderr.split(whereSeparator: \.isNewline).map(String.init)
        if let fatal = lines.last(where: isFailureLine) {
            return logMessage(fatal) ?? fatal
        }
        return lines.last.flatMap(logMessage) ?? ""
    }

    /// A fatal or error line: it ends the command and comes back as the error, so it is not also a progress line (m3-rev-1-06).
    static func isFailureLine(_ line: String) -> Bool {
        line.contains("level=fatal") || line.contains("level=error") || line.hasPrefix("FATA") || line.hasPrefix("ERRO")
    }

    static func socketPath(_ value: String?) -> String? {
        guard let value, !value.isEmpty else { return nil }
        return value.hasPrefix("unix://") ? String(value.dropFirst("unix://".count)) : value
    }
}
