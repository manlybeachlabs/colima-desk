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

    /// The page the link opens in the browser: the project's items go to `Brand.repo` (or a test build's override `project`), tagged with
    /// campaign help (D-041); nil for the items that act on the Mac.
    public func url(project: URL?) -> URL? {
        switch self {
        case .colimaDocs: return HelpLinks.colimaDocs
        case .showLogs, .copyDiagnostics: return nil
        case .help: return BrandLinks.help(project: project)
        case .reportBug: return BrandLinks.helpIssue(label: "bug", project: project)
        case .requestFeature: return BrandLinks.helpIssue(label: "enhancement", project: project)
        }
    }

    /// The items the Help menu shows: all of them (the project's home is `Brand.repo` since D-041; a test build may only override it).
    public static func shown(project: URL?) -> [HelpItem] { allCases }
}

/// Where the Help links go. The project's own links are the shared `Brand` ones (DeskKit); `DeskProjectURL` in Info.plist (from
/// `DESK_PROJECT_URL` in Scripts/build-app.sh) still overrides the repo for a test build.
public enum HelpLinks {
    public static let infoKey = Brand.projectOverrideKey
    public static let colimaDocs = ColimaLinks.github

    /// The override from an Info.plist dictionary; nil when missing, empty or not an http(s) URL.
    public static func project(info: [String: Any]?) -> URL? { Brand.projectOverride(info: info) }
}

/// The Help menu's items as menu commands (drawn by `ShellMenuCommands` in the Help menu, after the system's search field).
public enum HelpCommands {
    public static let commands: [DeskMenuCommand] = HelpItem.allCases.map { DeskMenuCommand(id: $0.commandID, title: $0.title, menu: .help) }

    public static func item(forCommand id: String) -> HelpItem? {
        HelpItem.allCases.first { $0.commandID == id }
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
