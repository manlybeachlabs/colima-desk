import ComposableArchitecture
import DeskKit
import Foundation

/// First run's "What Colima Desk needs" step (D-040, T14): Colima, the docker command and Krunkit (eligible Macs) in one list; Install with
/// Homebrew installs exactly the missing ones, one formula per brew call, only when pressed.
public struct ToolInstall: Equatable, Sendable {
    public enum Status: String, Equatable, Sendable { case waiting, installing, installed, failed }

    /// The tools this press installs, in order.
    public var queue: [DeskTool]
    public var status: [DeskTool: Status] = [:]
    /// Homebrew's last line per tool (under its row).
    public var lastLine: [DeskTool: String] = [:]
    /// What failed, in plain words, per tool.
    public var errors: [DeskTool: String] = [:]
    /// Every Homebrew line of this run (Show Output).
    public var log: [String] = []
    public var running = true

    public init(queue: [DeskTool]) {
        self.queue = queue
        for tool in queue { status[tool] = .waiting }
    }
}

/// How a tool's row reads.
public enum ToolRowState: Equatable, Sendable {
    /// nil: installed by this run, not read again yet.
    case installed(ToolReport.Found?)
    case missing
    /// Krunkit skipped for Apple Virtualization.
    case skipped
    case waiting
    case installing(String?)
    case failed(String)
}

extension FirstRunFeature.State {
    /// The tools as this run knows them: the read report, with Colima as the app finds it (Settings' path included). Not read yet (tests,
    /// previews): docker counts as installed and no Krunkit row, so only Colima decides, as before D-040.
    public var toolReport: ToolReport {
        var report = tools ?? ToolReport(found: [.docker: ToolReport.Found(path: "docker")], krunkitEligible: false, brewPath: "/opt/homebrew/bin/brew")
        if let path = colimaPath ?? settings.colimaPath {
            report.found[.colima] = ToolReport.Found(path: path, version: report.found[.colima]?.version)
        } else {
            report.found[.colima] = nil
        }
        return report
    }

    /// Krunkit dropped for Apple Virtualization (the same choice as the engine line, D-039).
    public var krunkitSkipped: Bool { engine.chosen == .vz }

    /// The tools Install with Homebrew would install now: the missing ones, Krunkit only when not skipped.
    public var toolsToInstall: [DeskTool] { toolReport.missing.filter { $0 != .krunkit || !krunkitSkipped } }

    /// The step shows while anything needed is missing, or an install runs.
    public var showsTools: Bool { load == .loaded && (!toolsToInstall.isEmpty || toolInstall?.running == true) }

    public var isInstallingTools: Bool { toolInstall?.running == true }

    /// The primary button: something is missing, Homebrew is there, nothing runs.
    public var canInstallTools: Bool { !toolsToInstall.isEmpty && toolReport.brewPath != nil && !isInstallingTools }

    /// The button says Try Again after a failure.
    public var toolsFailed: Bool { !(toolInstall?.errors.isEmpty ?? true) }

    public func toolRow(_ tool: DeskTool) -> ToolRowState {
        if let install = toolInstall, let status = install.status[tool] {
            switch status {
            case .waiting: if install.running { return .waiting }
            case .installing: return .installing(install.lastLine[tool])
            case .failed: if !toolReport.isInstalled(tool) { return .failed(install.errors[tool] ?? "Homebrew failed") }
            case .installed: return .installed(toolReport.found[tool])
            }
        }
        if let found = toolReport.found[tool] { return .installed(found) }
        if tool == .krunkit, krunkitSkipped { return .skipped }
        return .missing
    }
}
