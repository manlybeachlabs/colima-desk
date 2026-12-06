import DeskKit
import Foundation

/// The log files of one Colima profile, read only (never written, never truncated): Colima's daemon log, Lima's host agent log and the VM's
/// boot console, in the folders Colima uses (`$COLIMA_HOME`, Lima under `$LIMA_HOME`, default `<COLIMA_HOME>/_lima`).
public enum ColimaLogFiles {
    /// How much of the end of each file is read.
    public static let tailBytes = 96 * 1024
    public static let tailLines = 400

    /// The files of `profile`, in the order the tab shows them.
    public static func files(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) -> [(title: String, url: URL)] {
        let colima = URL(filePath: ColimaConfigFile.stateFolder(environment: environment))
        let lima = environment["LIMA_HOME"].flatMap { $0.isEmpty ? nil : URL(filePath: $0) } ?? colima.appending(path: "_lima")
        let instance = lima.appending(path: profile == "default" ? "colima" : "colima-\(profile)")
        return [("Colima", colima.appending(path: profile).appending(path: "daemon").appending(path: "daemon.log")),
                ("Lima", instance.appending(path: "ha.stderr.log")),
                ("Boot console", instance.appending(path: "serial.log"))]
    }

    /// The last lines of every file of `profile`.
    public static func read(profile: String, environment: [String: String] = ProcessInfo.processInfo.environment) -> [MachineLog] {
        files(profile: profile, environment: environment).map { file in
            guard let lines = tail(file.url) else { return MachineLog(title: file.title, path: file.url.path, lines: [], exists: false) }
            return MachineLog(title: file.title, path: file.url.path, lines: lines)
        }
    }

    /// The last `tailLines` lines of the last `tailBytes` bytes (a cut first line is dropped); nil when the file cannot be opened.
    public static func tail(_ url: URL) -> [String]? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        let size = (try? handle.seekToEnd()) ?? 0
        let start = size > UInt64(tailBytes) ? size - UInt64(tailBytes) : 0
        try? handle.seek(toOffset: start)
        let data = (try? handle.readToEnd()) ?? Data()
        var lines = String(decoding: data, as: UTF8.self).split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).map(String.init)
        if start > 0, !lines.isEmpty { lines.removeFirst() }
        while lines.last?.isEmpty == true { lines.removeLast() }
        return Array(lines.suffix(tailLines))
    }
}
