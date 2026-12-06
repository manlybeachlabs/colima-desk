import Foundation

/// One log file of a machine, read only: Colima's own, Lima's host agent, the VM's boot console (the Logs tab, parity M2).
public struct MachineLog: Equatable, Hashable, Sendable, Identifiable {
    public var id: String { title }
    /// "Colima", "Lima", "Boot console"
    public var title: String
    public var path: String
    /// The last lines, oldest first; empty when the file does not exist yet.
    public var lines: [String]
    public var exists: Bool

    public init(title: String, path: String, lines: [String], exists: Bool = true) {
        self.title = title
        self.path = path
        self.lines = lines
        self.exists = exists
    }
}

extension MachineLog {
    /// Canned log lines of a machine (the in-memory world and the pictures have no files).
    public static func samples(_ name: String) -> [MachineLog] {
        let lima = name == "default" ? "colima" : "colima-\(name)"
        return [
            MachineLog(title: "Colima", path: "~/.colima/\(name)/daemon/daemon.log", lines: [
                "time=\"2026-12-06T10:00:00+07:00\" level=info msg=\"starting colima [profile=\(name)]\"",
                "time=\"2026-12-06T10:00:01+07:00\" level=info msg=\"creating and starting ...\" context=vm",
                "time=\"2026-12-06T10:00:20+07:00\" level=info msg=\"provisioning ...\" context=docker",
                "time=\"2026-12-06T10:00:22+07:00\" level=info msg=done"]),
            MachineLog(title: "Lima", path: "~/.colima/_lima/\(lima)/ha.stderr.log", lines: [
                "{\"level\":\"info\",\"msg\":\"hostagent socket created\",\"time\":\"2026-12-06T10:00:02+07:00\"}",
                "{\"level\":\"info\",\"msg\":\"[VZ] - vm state change: running\",\"time\":\"2026-12-06T10:00:03+07:00\"}",
                "{\"level\":\"info\",\"msg\":\"Forwarding \\\"/var/run/docker.sock\\\" (guest) to the host\",\"time\":\"2026-12-06T10:00:10+07:00\"}"]),
            MachineLog(title: "Boot console", path: "~/.colima/_lima/\(lima)/serial.log", lines: [], exists: false),
        ]
    }
}
