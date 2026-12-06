import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureNetworks

/// The machines could not be read (the error world): the page shows that error with Try Again, never nothing (A3 live fix).
@MainActor
@Suite struct NetworksEngineUnavailableTests {
    @Test func networks_S26_unavailableShowsTheMachinesError() async {
        let first = DeskError(.commandFailed, "colima list failed")
        let again = DeskError(.commandFailed, "colima list failed again")
        let reads = LockIsolated(0)
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = nil }
        state.$engine.withLock { $0 = .unavailable(first) }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.machinesClient.list = { reads.withValue { $0 += 1 }; throw again }
            $0.networksClient.list = { _ in Issue.record("Docker must not be asked without a machine"); return [] }
        }
        await store.send(.onAppear) { $0.phase = .failed(first) }
        #expect(!EngineUnavailable.showsEngineOff(store.state.engine, hasAnswer: store.state.hasAnswer))
        await store.send(.refreshTapped)
        await store.receive(\.machinesChecked) { $0.phase = .failed(again) }
        #expect(reads.value == 1)
    }

    @Test func networks_S26_unknownShowsNothingUntilThePageHasAnAnswer() {
        #expect(EngineUnavailable.showsEngineOff(.unknown, hasAnswer: false))
        #expect(!EngineUnavailable.showsEngineOff(.unknown, hasAnswer: true))
        #expect(EngineUnavailable.showsEngineOff(.stopped(machine: "default", otherRunning: nil), hasAnswer: true))
        #expect(!EngineUnavailable.showsEngineOff(.running(machine: "default"), hasAnswer: false))
        #expect(!EngineState.unavailable(DeskError(.commandFailed, "x")).isKnownOff)
    }
}
