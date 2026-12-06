import Dependencies
import DependenciesMacros
import Foundation

/// The app's own facts for the Help menu and the About page: its version, the macOS version and its log folder.
/// `liveValue` reads the bundle and the system; `testValue` fails on any call.
@DependencyClient
public struct DiagnosticsClient: Sendable {
    /// "0.2.0 (12)".
    public var appVersion: @Sendable () -> String = { "" }
    /// "26.1 (25B78)".
    public var macOSVersion: @Sendable () -> String = { "" }
    /// A test build's override of the project's home (`DeskProjectURL`); nil: the links go to `Brand.repo`.
    public var projectURL: @Sendable () -> URL? = { nil }
    /// The app's log folder, made when missing: `~/Library/Logs/Colima Desk` of the run's home (a private run's own home).
    public var logFolder: @Sendable () -> String = { "" }
    /// Appends text to `operations.log` in the log folder (each finished Colima operation with Colima's lines).
    public var appendLog: @Sendable (_ text: String) -> Void = { _ in }
}

extension DiagnosticsClient: DependencyKey {
    public static let liveValue = DiagnosticsClient(
        appVersion: {
            let info = Bundle.main.infoDictionary ?? [:]
            let short = info["CFBundleShortVersionString"] as? String ?? "dev"
            let build = info["CFBundleVersion"] as? String
            return build.flatMap { $0 == short ? nil : "\(short) (\($0))" } ?? short
        },
        macOSVersion: {
            let v = ProcessInfo.processInfo.operatingSystemVersion
            return "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)"
        },
        projectURL: { Brand.projectOverride(info: Bundle.main.infoDictionary) },
        logFolder: {
            let home = ProcessInfo.processInfo.environment["HOME"] ?? NSHomeDirectory()
            let folder = URL(fileURLWithPath: home).appending(path: "Library/Logs/Colima Desk")
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            return folder.path
        },
        appendLog: { text in
            let home = ProcessInfo.processInfo.environment["HOME"] ?? NSHomeDirectory()
            let folder = URL(fileURLWithPath: home).appending(path: "Library/Logs/Colima Desk")
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let file = folder.appending(path: "operations.log")
            if !FileManager.default.fileExists(atPath: file.path) { FileManager.default.createFile(atPath: file.path, contents: nil) }
            guard let handle = try? FileHandle(forWritingTo: file) else { return }
            defer { try? handle.close() }
            _ = try? handle.seekToEnd()
            try? handle.write(contentsOf: Data(text.utf8))
        }
    )
    public static let testValue = previewValue
    public static let previewValue = DiagnosticsClient(appVersion: { "0.2.0 (1)" }, macOSVersion: { "26.1.0" }, projectURL: { nil }, logFolder: { "/tmp" }, appendLog: { _ in })
}

extension DependencyValues {
    public var diagnosticsClient: DiagnosticsClient {
        get { self[DiagnosticsClient.self] }
        set { self[DiagnosticsClient.self] = newValue }
    }
}

/// The text Copy Diagnostics puts on the pasteboard: versions and the machines' shape, no paths, no user name.
public enum Diagnostics {
    public struct MachineFacts: Equatable, Sendable {
        public var machine: Machine
        /// The Docker version of a running machine; nil when stopped or unreadable.
        public var docker: String?
        public init(machine: Machine, docker: String?) { self.machine = machine; self.docker = docker }
    }

    /// The three version lines (the app, macOS, Colima): the head of Copy Diagnostics, and all of the About page's Copy version info.
    public static func versionLines(app: String, macOS: String, colima: String?) -> [String] {
        ["Colima Desk \(app)", "macOS \(macOS)", "Colima \(colima ?? "not found")"]
    }

    public static func text(app: String, macOS: String, colima: String?, docker: DockerTarget?, machines: [MachineFacts]) -> String {
        var lines = versionLines(app: app, macOS: macOS, colima: colima)
        if let docker { lines.append("docker commands use: \(docker.words)") }
        if machines.isEmpty { lines.append("Machines: none") }
        for facts in machines {
            let m = facts.machine
            let gb = Double(m.memoryBytes) / Double(1 << 30)
            let memory = gb.rounded() == gb ? String(Int(gb)) : String(format: "%.1f", gb)
            var line = "Machine \(m.name): \(m.status.rawValue), \(m.vmType.rawValue), \(m.runtime.rawValue), \(m.arch), \(m.cpus) CPUs, \(memory) GB"
            if m.kubernetes { line += ", Kubernetes" }
            if let version = facts.docker { line += ", Docker \(version)" }
            lines.append(line)
        }
        return lines.joined(separator: "\n") + "\n"
    }
}
