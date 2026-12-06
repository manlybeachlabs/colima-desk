import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureImages

/// The machines could not be read (the error world): the page shows that error with Try Again, never nothing (A3 live fix).
@MainActor
@Suite struct ImagesEngineUnavailableTests {
    @Test func unavailableShowsTheMachinesErrorAndTryAgainReadsThemAgain() async {
        let first = DeskError(.commandFailed, "colima list failed")
        let again = DeskError(.commandFailed, "colima list failed again")
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = nil }
        state.$engine.withLock { $0 = .unavailable(first) }
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.machinesClient.list = { throw again }
            $0.imagesClient.list = { _ in Issue.record("Docker must not be asked without a machine"); return [] }
        }
        store.exhaustivity = .off
        await store.send(.onAppear) { $0.phase = .failed(first) }
        #expect(!EngineUnavailable.showsEngineOff(store.state.engine, hasAnswer: store.state.hasAnswer))
        await store.send(.refreshTapped)
        await store.receive(\.machinesChecked) { $0.phase = .failed(again) }
        await store.skipInFlightEffects()
    }
}
