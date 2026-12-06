import DeskKit
import Foundation

/// Pure rules of the machine sheet: name checks, host limits, Rosetta gating and the `colima start` summary.
public enum MachineFlags {
    public static let nameProblemWords = "Use lower case letters, digits and dashes only."
    public static let nameTakenWords = "A machine with this name exists."
    public static let nameReservedWords = "This name is reserved by Colima."

    /// Colima names a profile `colima` or `colima-<x>` the same as `default` or `<x>`.
    public static func shortName(_ name: String) -> String {
        if name == "colima" { return "default" }
        return name.hasPrefix("colima-") ? String(name.dropFirst("colima-".count)) : name
    }

    /// nil when the name is fine, else the sentence to show.
    public static func nameProblem(_ name: String, existing: [String], isNew: Bool) -> String? {
        if name.isEmpty { return nil }
        let ok = name.unicodeScalars.allSatisfy { ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "-" } && !name.hasPrefix("-")
        if !ok { return nameProblemWords }
        if isNew && (name == "colima" || name.hasPrefix("colima-")) { return nameReservedWords }
        if isNew && existing.contains(where: { shortName($0) == shortName(name) }) { return nameTakenWords }
        return nil
    }

    /// The guest is Apple silicon: the Mac's own architecture or aarch64 (the Mac is assumed Apple silicon).
    public static func rosettaAllowed(vmType: VMType, arch: MachineArch) -> Bool { vmType == .vz && arch != .x86_64 }

    public static let gib: Int64 = 1 << 30

    public static func cpuRange(_ host: HostResources) -> ClosedRange<Int> { 1...max(1, host.cpuCount) }
    public static func memoryRange(_ host: HostResources) -> ClosedRange<Int> { 1...max(1, Int(host.memoryBytes / gib)) }

    /// The biggest disk the slider offers when the Mac has less free space. A Colima disk is a sparse file, so free space is no limit
    /// when a machine is created: it only warns (`diskWarning`). A new machine gets the same default disk as `cdesk machines create`.
    public static let diskCeilingGiB = 2000

    /// Disk range: on edit from the current size (grow only); the top is a fixed ceiling, or more when the Mac has more free space.
    public static func diskRange(_ host: HostResources, current: Int?) -> ClosedRange<Int> {
        let free = Int(host.diskFreeBytes / gib)
        if let current { return current...max(current, current + free, diskCeilingGiB) }
        return 10...max(10, free, diskCeilingGiB)
    }

    /// The sentence to show when the disk (or its growth, on edit) is bigger than the free space of the Mac; nil otherwise.
    public static func diskWarning(_ host: HostResources, size: Int, current: Int?) -> String? {
        let free = Int(host.diskFreeBytes / gib)
        let needed = size - (current ?? 0)
        guard needed > free else { return nil }
        return "This Mac has \(free) GB free. The disk fills up as you use it; it may run out of space."
    }

    /// The `colima start` command. For a new machine every flag; for an edit only the flags that differ from `original`.
    public static func summary(_ c: MachineConfig, original: MachineConfig? = nil) -> String {
        var parts = ["colima", "start", "--profile", c.name.isEmpty ? "<name>" : c.name]
        func num(_ d: Double) -> String { d == d.rounded() ? String(Int(d)) : String(d) }
        func add(_ changed: Bool, _ flags: [String]) { if original == nil || changed { parts += flags } }
        let o = original ?? c
        add(c.cpus != o.cpus, ["--cpus", String(c.cpus)])
        add(c.memoryGiB != o.memoryGiB, ["--memory", num(c.memoryGiB)])
        add(c.diskGiB != o.diskGiB, ["--disk", String(c.diskGiB)])
        if original == nil {
            parts += ["--vm-type", c.vmType.rawValue, "--runtime", c.runtime.rawValue, "--arch", c.arch.rawValue]
        }
        add(c.kubernetes != o.kubernetes || c.kubernetesVersion != o.kubernetesVersion, c.kubernetes
            ? ["--kubernetes"] + (c.kubernetesVersion.map { ["--kubernetes-version", $0] } ?? []) : ["--kubernetes=false"])
        if c.vmType == .vz, c.vzRosetta != o.vzRosetta || (original == nil && c.vzRosetta) { parts.append(c.vzRosetta ? "--vz-rosetta" : "--vz-rosetta=false") }
        if original == nil || c.mounts != o.mounts { for m in c.mounts { parts += ["--mount", m.writable ? "\(m.location):w" : m.location] } }
        add(c.mountType != o.mountType, ["--mount-type", c.mountType.rawValue])
        if original == nil || c.activate != o.activate { parts.append(c.activate ? "--activate" : "--activate=false") }
        return parts.joined(separator: " ")
    }

    /// The summary for the screen: the command on the first line, then one flag with its values per line, so a flag never breaks at its dashes.
    public static func summaryLayout(_ summary: String) -> String {
        var lines: [String] = []
        for token in summary.split(separator: " ") {
            if lines.isEmpty { lines.append(String(token)) }
            else if token.hasPrefix("--") { lines.append("  " + token) }
            else { lines[lines.count - 1] += " " + token }
        }
        return lines.joined(separator: "\n").replacingOccurrences(of: "--", with: "--\u{2060}")
    }
}
