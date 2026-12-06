import ComposableArchitecture
import Dependencies
import DependenciesMacros
import DeskKit
import Foundation
import SwiftUI

/// The Help menu (parity B4, OrbStack's Help menu cut to what Colima Desk has): the app's help, Colima's documentation, Report a Bug,
/// Request a Feature, Show Logs (the app's own log folder) and Copy Diagnostics (versions only, never a path with the person's name).
public enum HelpItem: String, CaseIterable, Equatable, Sendable {
    case help, colimaDocs, reportBug, requestFeature, showLogs, copyDiagnostics

    public var title: String {
        switch self {
        case .help: "Colima Desk Help"
        case .colimaDocs: "Colima Documentation"
        case .reportBug: "Report a Bug"
        case .requestFeature: "Request a Feature"
        case .showLogs: "Show Logs"
        case .copyDiagnostics: "Copy Diagnostics"
        }
    }

    /// The menu command id (`shell-help-<item>`).
    public var commandID: String { "shell-help-\(rawValue)" }

    /// The page the link opens in the browser, with the project's home `project` (nil: the build names none); nil for the items that act
    /// on the Mac, and for the project's items when there is no project home.
    public func url(project: URL?) -> URL? {
        switch self {
        case .colimaDocs: return HelpLinks.colimaDocs
        case .showLogs, .copyDiagnostics: return nil
        case .help: return project
        case .reportBug: return project.map(HelpLinks.issue(label: "bug"))
        case .requestFeature: return project.map(HelpLinks.issue(label: "enhancement"))
        }
    }

    /// The items the Help menu shows: the project's own (Help, Report a Bug, Request a Feature) only when the build names its home.
    public static func shown(project: URL?) -> [HelpItem] {
        allCases.filter { project != nil || ![.help, .reportBug, .requestFeature].contains($0) }
    }
}

/// Where the Help links go. The project's home is not in the source: the build writes it into Info.plist (`DeskProjectURL`, from
/// `DESK_PROJECT_URL` in Scripts/build-app.sh); without it the project's items are hidden.
public enum HelpLinks {
    public static let infoKey = "DeskProjectURL"
    public static let colimaDocs = URL(string: "https://github.com/abiosoft/colima")!

    /// The project's home from an Info.plist dictionary; nil when missing, empty or not an http(s) URL.
    public static func project(info: [String: Any]?) -> URL? {
        guard let text = (info?[infoKey] as? String)?.trimmingCharacters(in: .whitespaces), !text.isEmpty,
              let url = URL(string: text), url.scheme == "https" || url.scheme == "http" else { return nil }
        return url
    }

    /// A new issue on the project with a label (GitHub's form).
    static func issue(label: String) -> (URL) -> URL {
        { $0.appending(path: "issues/new").appending(queryItems: [URLQueryItem(name: "labels", value: label)]) }
    }
}

/// The Help menu's items as menu commands (drawn by `ShellMenuCommands` in the Help menu, after the system's search field).
public enum HelpCommands {
    public static let commands: [DeskMenuCommand] = HelpItem.allCases.map { DeskMenuCommand(id: $0.commandID, title: $0.title, menu: .help) }

    public static func item(forCommand id: String) -> HelpItem? {
        HelpItem.allCases.first { $0.commandID == id }
    }
}

/// The app's own facts for the Help menu: its version, the macOS version and its log folder.
/// `liveValue` reads the bundle and the system; `testValue` fails on any call.
@DependencyClient
public struct DiagnosticsClient: Sendable {
    /// "0.2.0 (12)".
    public var appVersion: @Sendable () -> String = { "" }
    /// "26.1 (25B78)".
    public var macOSVersion: @Sendable () -> String = { "" }
    /// The project's home from the build (`DeskProjectURL`); nil when the build names none.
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
        projectURL: { HelpLinks.project(info: Bundle.main.infoDictionary) },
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

/// One finished operation as the log file keeps it: a header line, then Colima's lines indented.
public enum OperationLogText {
    public static func entry(_ op: DeskOperation, finished: Date) -> String {
        let stamp = ISO8601DateFormatter.string(from: finished, timeZone: .current, formatOptions: [.withInternetDateTime])
        var text = "\(stamp) \(op.kind.rawValue) \(op.machine): \(op.state.rawValue)"
        if let error = op.error { text += " (\(error.message))" }
        text += "\n"
        for line in op.progress { text += "  \(line)\n" }
        return text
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

    public static func text(app: String, macOS: String, colima: String?, docker: DockerTarget?, machines: [MachineFacts]) -> String {
        var lines = [
            "Colima Desk \(app)",
            "macOS \(macOS)",
            "Colima \(colima ?? "not found")",
        ]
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
