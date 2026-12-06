import ComposableArchitecture
import DeskKit
import Foundation

// First run's "What Colima Desk needs" step (D-040, T14): `ToolInstall` and `ToolRowState` live in DeskKit (ToolsChecklist.swift), shared
// with the not-installed pages.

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
        ToolRowState.of(tool, report: toolReport, install: toolInstall, krunkitSkipped: krunkitSkipped)
    }
}
