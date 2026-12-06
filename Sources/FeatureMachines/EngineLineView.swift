import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The engine line before a create (D-039) over the engine store: the shared engine block (`EngineChoiceView`, the same on every Docker
/// page's no-machine state, EV2-05): the line with an (i), "Use Apple Virtualization instead" / "Use Krunkit instead", Install Krunkit with
/// its steps, the command to copy without Homebrew, Check Again.
public struct EngineLineView: View {
    @Bindable var store: StoreOf<DefaultEngineFeature>
    let idPrefix: String
    let alignment: HorizontalAlignment
    /// The sheet's form: the Engine row already says why Krunkit is off and has the choices, so only Install Krunkit and its steps show.
    let inForm: Bool

    public init(store: StoreOf<DefaultEngineFeature>, idPrefix: String, alignment: HorizontalAlignment = .center, inForm: Bool = false) {
        self.inForm = inForm
        self.store = store
        self.idPrefix = idPrefix
        self.alignment = alignment
    }

    public var body: some View {
        EngineChoiceView(.engine(store.state), idPrefix: idPrefix, actions: .engine(store), alignment: alignment, inForm: inForm)
    }

    /// Install Krunkit's two steps (the shared block's rows).
    static func installRows(_ install: DefaultEngineFeature.Install) -> [StepRow] {
        EngineChoiceModel.installRows(EngineChoiceModel.Install(install))
    }
}
