import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// "What Colima Desk needs" (D-040, T14): the shared list (`ToolChecklistView`, also on the not-installed Machines and Commands pages) filled
/// from first run's state. First run keeps its ids (`first-run-tools`, `first-run-tool-<tool>`, `first-run-tools-install`, …).
struct FirstRunToolsView: View {
    let store: StoreOf<FirstRunFeature>

    var body: some View {
        let state = store.state
        ToolChecklistView(
            .tools(report: state.toolReport, rows: { state.toolRow($0) }, toInstall: state.toolsToInstall, canInstall: state.canInstallTools,
                   failed: state.toolsFailed, installing: state.isInstallingTools, checking: state.isChecking, log: state.toolInstall?.log ?? [],
                   showsOutput: state.showsToolOutput, copiedCommand: state.copiedCommand),
            idPrefix: "first-run",
            actions: ToolChecklistActions(
                install: { store.send(.toolsInstallTapped) }, checkAgain: { store.send(.checkAgain) }, cancel: { store.send(.toolsCancelTapped) },
                toggleOutput: { store.send(.toolsOutputToggled) }, copy: { store.send(.copyCommandTapped($0)) },
                useVZ: { store.send(.toolsUseVZTapped) }, useKrunkit: { store.send(.toolsUseKrunkitTapped) }))
    }

    /// The row's state in one word (its accessibility value).
    static func value(_ state: ToolRowState) -> String { state.word }
}
