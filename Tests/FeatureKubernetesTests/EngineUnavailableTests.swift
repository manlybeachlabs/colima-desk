import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureKubernetes

/// The machines could not be read (the error world): the page shows that error with Try Again, never nothing (A3 live fix).
@MainActor
@Suite struct KubernetesEngineUnavailableTests {
    @Test func unavailableShowsTheMachinesErrorAndTryAgainReadsThemAgain() async {
        let first = DeskError(.commandFailed, "colima list failed")
        let again = DeskError(.commandFailed, "colima list failed again")
        var state = KubernetesFeature.State()
        state.$machine.withLock { $0 = nil }
        state.$engine.withLock { $0 = .unavailable(first) }
        let store = TestStore(initialState: state) { KubernetesFeature() } withDependencies: {
            $0.machinesClient.list = { throw again }
            $0.continuousClock = ImmediateClock()
            $0.date = .constant(Date(timeIntervalSince1970: 1_780_000_000))
        }
        store.exhaustivity = .off
        await store.send(.onAppear) { $0.load = .failed(first) }
        #expect(!EngineUnavailable.showsEngineOff(store.state.engine, hasAnswer: store.state.hasAnswer))
        await store.send(.reload)
        await store.receive(\.machinesChecked) { $0.load = .failed(again) }
        await store.skipInFlightEffects()
    }
}
