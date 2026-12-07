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

    /// The step of a machine operation one Colima line belongs to (from its `context=` and its words).
    public enum Step: String, Sendable, CaseIterable, Equatable {
        /// The Linux disk image download of a first create.
        case download
        /// Creating, booting or stopping the VM (`context=vm`).
        case vm
        /// The container runtime inside the VM (`context=docker`, `containerd`, `incus`).
        case docker
        /// Colima downloads and installs Kubernetes (k3s) into the VM: `downloading and installing ...`, `installing ...`,
        /// `loading oci images ...` with `context=kubernetes` (T3; it read as the Linux image download before).
        case kubernetesDownload
        /// Kubernetes inside the VM (`context=kubernetes`).
        case kubernetes
        /// Pointing docker commands (the Docker context) at the machine.
        case dockerCommands
    }

    /// One Colima progress line, read: the words to show, the step it belongs to and a done fraction when the line has a percentage.
    public struct Progress: Equatable, Sendable {
        public var text: String
        public var step: Step?
        public var fraction: Double?
        public init(text: String, step: Step? = nil, fraction: Double? = nil) {
            self.text = text
            self.step = step
            self.fraction = fraction
        }
    }

    /// Reads one line Colima printed (`time=… level=info msg="provisioning ..." context=docker`, `INFO[0000] starting colima`, or a bare
    /// download bar `  42.0% …`): its tidy words (first letter upper case, " ..." as "…", the subject named), its step and its fraction.
    /// Nil for blank lines and failure lines (those come back as the error, m3-rev-1-06).
    public static func progress(_ line: String) -> Progress? {
        guard !isFailureLine(line), var message = logMessage(line), !message.isEmpty else { return nil }
        // `docker context create` echoes the context's name alone ("colima", "colima-work") before "Successfully created context": not words.
        let bare = line.trimmingCharacters(in: .whitespacesAndNewlines)
        if bare.hasPrefix("colima"), !bare.contains(" "), !bare.contains("=") { return nil }
        let context = contextValue(line)
        // `INFO[0001] starting ...      context=vm`: the bracket form keeps the field in the message.
        if let field = message.range(of: " context=") { message = message[..<field.lowerBound].trimmingCharacters(in: .whitespaces) }
        let fraction = percentage(in: message)
        let lower = message.lowercased()
        let step: Step?
        let kube = context == "kubernetes" || context == "k8s"
        if lower.hasPrefix("stopping") {
            // An edit or restart stops the machine first: those lines start no step of the start that follows.
            step = nil
        } else if kube, lower.hasPrefix("provisioning") || lower.contains("download") || lower.contains("installing") || lower.hasPrefix("loading oci images") || lower.hasPrefix("changing runtime") {
            step = .kubernetesDownload
        } else if lower.contains("download") || lower.hasPrefix("decompressing") || (fraction != nil && context == nil) {
            step = .download
        } else if lower.contains("docker context") || lower.contains("setting up context") || lower.hasPrefix("successfully created context") {
            step = .dockerCommands
        } else if context == nil, isLimaBootLine(lower) {
            // Lima's own lines while the VM boots carry no `context=`: the machine step (it ran silent for 20 s on a first create).
            step = .vm
        } else {
            switch context {
            case "vm": step = .vm
            case "docker", "containerd", "incus": step = .docker
            case "kubernetes", "k8s": step = .kubernetes
            default: step = nil
            }
        }
        let subject: String?
        switch step {
        case .download: subject = nil
        case .kubernetesDownload: subject = lower.hasPrefix("loading") ? nil : "Kubernetes"
        default: subject = context == "vm" ? "the machine" : kube ? "Kubernetes" : context
        }
        return Progress(text: plainWords(tidy(message, subject: subject)), step: step, fraction: fraction)
    }

    /// Lima's boot lines: `Starting the instance …`, `[hostagent] …`, `( 1/5) 🕐 SSH connection`, `SSH Local Port`, `Resize instance …`, `READY.`
    static func isLimaBootLine(_ lower: String) -> Bool {
        lower.hasPrefix("starting the instance") || lower.hasPrefix("[hostagent]") || lower.hasPrefix("(") || lower.hasPrefix("ssh local port")
            || lower.hasPrefix("resize instance") || lower.hasPrefix("ready.")
    }

    /// Colima's and Lima's lines in plain words for "Colima: <latest line>" (no emoji, no `[hostagent]`, no "(essential)"):
    /// `( 1/5) 🕐 SSH connection (essential)` → `Waiting for SSH connection (1 of 5)`; `( 1/5) ✅ SSH connection` → `SSH connection ready (1 of 5)`;
    /// `[hostagent] Guest agent is running` → `Guest agent is running`; `READY. Run `limactl shell …`` → `Machine ready`.
    public static func plainWords(_ text: String) -> String {
        var line = text.trimmingCharacters(in: .whitespaces)
        if line.lowercased().hasPrefix("[hostagent] ") { line = String(line.dropFirst("[hostagent] ".count)) }
        if line.hasPrefix("READY.") { return "Machine ready" }
        if let m = line.wholeMatch(of: #/\(\s*(\d+)\s*/\s*(\d+)\)\s*(\S+)\s+(.*)/#) {
            var what = String(m.output.4).replacingOccurrences(of: "(essential)", with: "").trimmingCharacters(in: .whitespaces)
            if let first = what.first { what = first.uppercased() + what.dropFirst() }
            let count = "(\(m.output.1) of \(m.output.2))"
            let mark = String(m.output.3)
            if mark.contains("✅") { return "\(what) ready \(count)" }
            if mark.contains("❌") || mark.contains("⚠") { return "\(what) failed \(count)" }
            // "SSH connection" keeps its capitals; "User session …" reads "user session …" mid-sentence.
            let lowered = what.dropFirst().first?.isLowercase == true ? what.prefix(1).lowercased() + what.dropFirst() : what
            return "Waiting for \(lowered) \(count)"
        }
        // Any other emoji or pictograph goes.
        line = String(String.UnicodeScalarView(line.unicodeScalars.filter { !($0.properties.isEmojiPresentation || ($0.properties.isEmoji && $0.value >= 0x2000) || $0.value == 0xFE0F) }))
        line = line.replacingOccurrences(of: "  ", with: " ").trimmingCharacters(in: .whitespaces)
        guard let first = line.first else { return line }
        return first.uppercased() + line.dropFirst()
    }

    /// The `context=` value of a logrus line, nil when it has none.
    static func contextValue(_ line: String) -> String? {
        guard let range = line.range(of: " context=") else { return nil }
        var rest = line[range.upperBound...]
        if rest.first == "\"" { rest = rest.dropFirst(); return String(rest.prefix { $0 != "\"" }) }
        let value = rest.prefix { !$0.isWhitespace }
        return value.isEmpty ? nil : String(value)
    }

    /// The last percentage of a line (`42%`, `42.5 %`) as 0...1; nil without one.
    static func percentage(in text: String) -> Double? {
        guard let last = text.matches(of: #/(\d{1,3}(?:\.\d+)?)\s?%/#).last, let value = Double(last.output.1), value <= 100 else { return nil }
        return value / 100
    }

    /// `provisioning ...` with subject `docker` → `Provisioning docker…`; `starting colima [profile=work]` → `Starting colima [profile=work]`.
    static func tidy(_ message: String, subject: String?) -> String {
        var text = message.trimmingCharacters(in: .whitespaces)
        if text.hasSuffix("...") {
            text = String(text.dropLast(3)).trimmingCharacters(in: .whitespaces)
            if let subject, !subject.isEmpty { text += " " + subject }
            text += "…"
        }
        guard let first = text.first else { return text }
        return first.uppercased() + text.dropFirst()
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
