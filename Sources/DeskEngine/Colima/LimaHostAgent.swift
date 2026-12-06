import Darwin
import DeskKit
import Foundation

/// The process that runs a Colima machine on the Mac: Lima's host agent (with the `vz` driver the VM runs inside it). Its pid is in
/// `<LIMA_HOME>/colima[-<profile>]/ha.pid` (LIMA_HOME defaults to `<COLIMA_HOME>/_lima`). Read only; the process is never signalled.
public enum LimaHostAgent {
    /// The instance folder of `profile` in Lima's home.
    public static func instanceFolder(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        let colima = URL(filePath: ColimaConfigFile.stateFolder(environment: environment))
        let lima = environment["LIMA_HOME"].flatMap { $0.isEmpty ? nil : URL(filePath: $0) } ?? colima.appending(path: "_lima")
        return lima.appending(path: profile == "default" ? "colima" : "colima-\(profile)")
    }

    public static func pidFile(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        instanceFolder(profile: profile, environment: environment).appending(path: "ha.pid")
    }

    /// The pid in the file; nil when there is no file or no number.
    public static func pid(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) -> Int32? {
        guard let text = try? String(contentsOf: pidFile(profile: profile, environment: environment), encoding: .utf8) else { return nil }
        return Int32(text.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// One reading of the host agent of `profile`.
    public static func sample(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) throws -> MachineProcessSample {
        guard let pid = pid(profile: profile, environment: environment) else {
            throw DeskError(.commandFailed, "The machine's process was not found", recovery: "Start the machine, or try again in a moment")
        }
        return try sample(pid: pid)
    }

    /// CPU time and memory of `pid` (`proc_pid_rusage`; the same user's processes need no rights).
    public static func sample(pid: Int32) throws -> MachineProcessSample {
        var info = rusage_info_v4()
        let rc = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
        }
        guard rc == 0 else {
            throw DeskError(.commandFailed, "The machine's process could not be read", recovery: "Try again in a moment")
        }
        var base = mach_timebase_info_data_t()
        mach_timebase_info(&base)
        let ticks = info.ri_user_time + info.ri_system_time
        let nanos = base.denom == 0 ? ticks : ticks * UInt64(base.numer) / UInt64(base.denom)
        return MachineProcessSample(pid: pid, cpuTimeNanos: nanos, memoryBytes: Int64(clamping: info.ri_phys_footprint),
                                    wallNanos: clock_gettime_nsec_np(CLOCK_UPTIME_RAW))
    }
}
