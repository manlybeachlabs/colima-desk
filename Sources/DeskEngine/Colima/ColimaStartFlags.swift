import DeskKit
import Foundation

/// `colima start` flags of a MachineConfig. Create passes every field; `--activate=false` unless the config asks to activate.
public enum ColimaStartFlags {
    public static func arguments(for config: MachineConfig) -> [String] {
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
        args += ["--vz-rosetta=\(config.vzRosetta)", "--mount-type", config.mountType.rawValue,
                 "--network-address=\(config.networkAddress)", "--ssh-agent=\(config.sshAgent)",
                 "--port-forwarder", config.portForwarder.rawValue]
        for mount in config.mounts { args += ["--mount", mount.writable ? "\(mount.location):w" : mount.location] }
        for server in config.dns { args += ["--dns", server] }
        for key in config.env.keys.sorted() { args += ["--env", "\(key)=\(config.env[key] ?? "")"] }
        if let hostname = config.hostname, !hostname.isEmpty { args += ["--hostname", hostname] }
        args.append("--activate=\(config.activate)")
        return args
    }

    static func number(_ value: Double) -> String {
        value == value.rounded() ? String(Int(value)) : String(format: "%g", value)
    }
}
