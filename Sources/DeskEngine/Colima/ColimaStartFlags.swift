import DeskKit
import Foundation

/// `colima start` flags of a MachineConfig. Create passes every field; `--activate=false` unless the config asks to activate.
public enum ColimaStartFlags {
    /// - Parameter current: the machine's present configuration on an edit. Colima keeps the old value of a list flag that is not passed, so a list
    ///   that became empty is cleared explicitly (`--mount none`, `--dns=`, `--env=`, `--hostname=`).
    public static func arguments(for config: MachineConfig, replacing current: MachineConfig? = nil) -> [String] {
        var args = ["start", "--profile", config.name,
                    "--cpus", String(config.cpus),
                    "--memory", number(config.memoryGiB),
                    "--disk", String(config.diskGiB),
                    "--root-disk", String(config.rootDiskGiB),
                    "--vm-type", config.vmType.rawValue,
                    "--runtime", config.runtime.rawValue,
                    "--arch", config.arch.rawValue,
                    "--kubernetes=\(config.kubernetes)"]
        if config.kubernetes, let version = config.kubernetesVersion, !version.isEmpty { args += ["--kubernetes-version", version] }
        // `--vz-rosetta` belongs to Apple Virtualization only: a krunkit or qemu machine never gets it (D-039).
        if config.vmType == .vz { args.append("--vz-rosetta=\(config.vzRosetta)") }
        args += ["--mount-type", config.mountType.rawValue,
                 "--network-address=\(config.networkAddress)", "--ssh-agent=\(config.sshAgent)",
                 "--port-forwarder", config.portForwarder.rawValue]
        if let current, config.mounts.isEmpty, !current.mounts.isEmpty { args += ["--mount", "none"] }
        for mount in config.mounts { args += ["--mount", mount.writable ? "\(mount.location):w" : mount.location] }
        if let current, config.dns.isEmpty, !current.dns.isEmpty { args.append("--dns=") }
        for server in config.dns { args += ["--dns", server] }
        if let current, config.env.isEmpty, !current.env.isEmpty { args.append("--env=") }
        for key in config.env.keys.sorted() { args += ["--env", "\(key)=\(config.env[key] ?? "")"] }
        if let hostname = config.hostname, !hostname.isEmpty { args += ["--hostname", hostname] }
        else if let current, !(current.hostname ?? "").isEmpty { args.append("--hostname=") }
        args.append("--activate=\(config.activate)")
        return args
    }

    /// The fields Colima will not change on an existing machine (it drops them with a warning and exits 0). nil when the edit is possible.
    public static func fixedFieldChange(from current: MachineConfig, to config: MachineConfig) -> DeskError? {
        var fields: [String] = []
        if config.arch != current.arch { fields.append("architecture") }
        if config.vmType != current.vmType { fields.append("VM type") }
        if config.runtime != current.runtime { fields.append("container runtime") }
        if config.mountType != current.mountType { fields.append("mount type") }
        if current.networkAddress, !config.networkAddress { fields.append("network address") }
        if config.diskGiB < current.diskGiB { fields.append("disk size (it cannot shrink)") }
        guard !fields.isEmpty else { return nil }
        return DeskError(.invalidInput, "Colima cannot change the \(fields.joined(separator: ", ")) of an existing machine",
                         recovery: "Delete the machine and create it again with the new setting")
    }

    static func number(_ value: Double) -> String {
        value == value.rounded() ? String(Int(value)) : String(format: "%g", value)
    }
}
