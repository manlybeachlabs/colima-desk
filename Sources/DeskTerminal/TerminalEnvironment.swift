import DeskKit
import SwiftUI

extension EnvironmentValues {
    /// The exec client the terminal tabs open their sessions with. The app sets the chosen backend's (fake or live) at the root; a view
    /// that is not under the app (a snapshot, a preview) gets an empty one, which fails to open.
    @Entry public var terminalExec: ExecClient = ExecClient()
}

extension FocusedValues {
    /// The terminal on screen in the key window: the View menu's terminal items (`TerminalCommands`) act on it.
    @Entry public var terminalModel: TerminalModel?
}

/// A terminal pane that owns its `TerminalModel` (view state, not TCA state: the model holds a live session and an AppKit view).
/// `open` starts the session for a size; a snapshot render (`isStaticRender`) draws an empty screen and opens nothing.
public struct OwnedTerminalPane: View {
    @Environment(\.isStaticRender) private var isStatic
    @State private var model: TerminalModel

    /// Give the pane an `.id` of its target (machine, container): a new target makes a new model and session.
    public init(title: String, open: @escaping TerminalModel.Opener) {
        _model = State(initialValue: TerminalModel(title: title, open: open))
    }

    public var body: some View {
        TerminalPaneView(model: model, staticLines: isStatic ? [] : nil)
            .focusedSceneValue(\.terminalModel, model)
    }

}
