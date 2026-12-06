import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import DeskTerminal
import SwiftUI

/// The detail column: a head (name and state), the tab bar and the chosen tab.
struct DetailView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<DetailFeature>
    let container: Container?

    /// The chosen tab directly under the toolbar row: the name, state and tabs are in the list row and the toolbar (OrbStack's detail has no head).
    var body: some View {
        tab
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    @ViewBuilder private var tab: some View {
        switch store.tab {
        case .info:
            InfoView(store: store.scope(state: \.info, action: \.info), container: container)
        case .stats:
            if let child = store.scope(state: \.stats, action: \.stats) { StatsView(store: child) }
        case .logs:
            if let child = store.scope(state: \.logs, action: \.logs) { LogsView(store: child) }
        case .terminal:
            // DeskTerminal's pane with a view-owned model (the shell is /bin/sh). A container that is not running has no shell to open.
            if case .container(let id) = store.info.target {
                if let note = ContainersListModel.terminalNote(container) {
                    ContainerTerminalNote(text: note) { store.send(.terminalRetryTapped) }
                } else {
                    ContainerTerminalPane(machine: store.info.machine, containerID: id, title: container?.name ?? id)
                }
            }
        case .files:
            if let child = store.scope(state: \.files, action: \.files) { FilesView(store: child) }
        }
    }
}

/// The Terminal tab's pane: a shell in the container through `ExecClient.container`.
private struct ContainerTerminalPane: View {
    @Environment(\.terminalExec) private var exec
    let machine: String
    let containerID: String
    let title: String

    var body: some View {
        let exec = exec, machine = machine, containerID = containerID
        VStack(spacing: 0) {
            OwnedTerminalPane(title: title) { size in try await exec.container(machine, containerID, ContainersListModel.terminalShell, size) }
                .id("\(machine)/\(containerID)")
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("terminal-root")
    }
}

/// The Terminal tab of a container that is not running.
private struct ContainerTerminalNote: View {
    let text: String
    let tryAgain: () -> Void

    var body: some View {
        VStack(spacing: CastleSpace.m) {
            QuietNote(text)
            Button("Try Again", action: tryAgain).buttonStyle(.castle(.secondary)).accessibilityIdentifier("terminal-try-again")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("terminal-not-running")
    }
}
