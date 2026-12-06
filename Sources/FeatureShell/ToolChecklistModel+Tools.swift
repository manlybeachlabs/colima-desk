import CastleDesign
import ComposableArchitecture
import DeskKit

// The same mapping in FeatureFirstRun, FeatureMachines, FeatureCommands and FeatureShell (every Docker page's not-installed state, EV2-06) (features do not import each other; CastleDesign does not know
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

extension ToolChecklistModel {
    /// The list of a not-installed page.
    static func page(_ state: ToolsChecklistFeature.State) -> ToolChecklistModel {
        tools(report: state.report, rows: { state.row($0) }, toInstall: state.toolsToInstall, canInstall: state.canInstall, failed: state.failed,
              installing: state.isInstalling, checking: state.isChecking, log: state.install?.log ?? [], showsOutput: state.showsOutput,
              copiedCommand: state.copiedCommand)
    }
}

extension ToolChecklistActions {
    /// The buttons of a not-installed page's list, sent to its tools store.
    @MainActor static func page(_ store: StoreOf<ToolsChecklistFeature>) -> ToolChecklistActions {
        ToolChecklistActions(
            install: { store.send(.installTapped) }, checkAgain: { store.send(.checkAgain) }, cancel: { store.send(.cancelTapped) },
            toggleOutput: { store.send(.outputToggled) }, copy: { store.send(.copyCommandTapped($0)) },
            useVZ: { store.send(.useVZTapped) }, useKrunkit: { store.send(.useKrunkitTapped) })
    }
}
