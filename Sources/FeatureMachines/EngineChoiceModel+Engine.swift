import CastleDesign
import ComposableArchitecture
import DeskKit

// The same mapping in FeatureMachines and FeatureShell (features do not import each other; CastleDesign does not know DeskKit's engine):
// the engine store into the shared engine block's plain values (EV2-05: the Machines page and every Docker page draw the same block).

extension EngineChoiceModel {
    /// The block of an engine store's state.
    static func engine(_ state: DefaultEngineFeature.State) -> EngineChoiceModel {
        EngineChoiceModel(
            line: state.line, blocked: state.blocked, showsInfo: state.showsInfo, infoShown: state.infoShown, showsUseVZ: state.showsUseVZ,
            showsUseKrunkit: state.showsUseKrunkit, showsInstall: state.showsInstall, showsCopyCommand: state.showsCopyCommand,
            showsCheckAgain: state.showsCheckAgain, installCommand: EngineCapability.installCommand, copied: state.copied,
            install: state.install.map(Install.init),
            words: Words(useVZ: EngineWords.useVZ, useKrunkit: EngineWords.useKrunkit, installKrunkit: EngineWords.installKrunkit,
                         detailsTitle: "Lightweight engine (Krunkit)", details: EngineWords.krunkitDetails))
    }
}

extension EngineChoiceModel.Install {
    init(_ install: DefaultEngineFeature.Install) { self.init(lines: install.lines, running: install.running, error: install.error) }
}

extension EngineChoiceActions {
    /// The block's buttons, sent to the engine store.
    @MainActor static func engine(_ store: StoreOf<DefaultEngineFeature>) -> EngineChoiceActions {
        EngineChoiceActions(
            info: { store.send(.infoTapped) }, infoDismissed: { store.send(.infoDismissed) }, useVZ: { store.send(.useVZTapped) },
            useKrunkit: { store.send(.useKrunkitTapped) }, install: { store.send(.installTapped) }, copyCommand: { store.send(.copyCommandTapped) },
            checkAgain: { store.send(.checkAgainTapped) })
    }
}
