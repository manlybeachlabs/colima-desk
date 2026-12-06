import CastleDesign
import DeskKit

// The same mapping in FeatureFirstRun, FeatureMachines and FeatureCommands (features do not import each other; CastleDesign does not know
// DeskKit's tools): DeskKit's tool rows into the shared list's plain values.

extension ToolChecklistModel {
    /// The list from a tools report, each tool's row, and this run's install.
    static func tools(report: ToolReport, rows: (DeskTool) -> ToolRowState, toInstall: [DeskTool], canInstall: Bool, failed: Bool, installing: Bool,
                      checking: Bool, log: [String], showsOutput: Bool, copiedCommand: String?) -> ToolChecklistModel {
        ToolChecklistModel(
            title: ToolWords.title, lead: ToolWords.lead,
            rows: report.tools.map { tool in
                Row(id: tool.rawValue, title: tool.isOptional ? "\(tool.title) · \(ToolWords.optional)" : tool.title, help: tool.why,
                    state: RowState(rows(tool)), engineChoice: tool == .krunkit)
            },
            noBrew: report.brewPath == nil && !toInstall.isEmpty
                ? NoBrew(sentence: ToolWords.noBrew, brewCommand: ToolWords.homebrewInstallCommand, installCommand: ToolWords.brewInstallCommand(toInstall))
                : nil,
            installTitle: canInstall ? (failed ? "Try Again" : ToolWords.install) : nil,
            installing: installing, checking: checking, log: log, showsOutput: showsOutput, copiedCommand: copiedCommand,
            engine: EngineWords(useVZ: DeskKit.EngineWords.useVZ, useKrunkit: DeskKit.EngineWords.useKrunkit, skipped: ToolWords.skipped,
                                detailsTitle: "Lightweight engine (Krunkit)", details: DeskKit.EngineWords.krunkitDetails))
    }
}

extension ToolChecklistModel.RowState {
    init(_ state: ToolRowState) {
        switch state {
        case let .installed(found): self = .installed(found.map(ToolWords.foundLine))
        case .missing: self = .missing
        case .skipped: self = .skipped
        case .waiting: self = .waiting
        case let .installing(line): self = .installing(line)
        case let .failed(words): self = .failed(words)
        }
    }
}
