import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureKubernetes

/// The machines could not be read (the error world): the page shows that error with Try Again, never nothing (A3 live fix).
@MainActor
@Suite struct KubernetesEngineUnavailableTests {
    @Test func CASE_K8S_38_unavailableShowsTheMachinesError() async {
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

    /// T12: "not running" from the page's own read while the shell says `.unknown` (start on open deciding) is no answer: the page shows
    /// the engine-off slot, which draws nothing while unknown, never "Machine is stopped"; once the shell knows, the read is an answer again.
    @Test func CASE_K8S_39_notRunningWhileShellUnknownShowsNothing() {
        var state = KubernetesFeature.State()
        state.$machine.withLock { $0 = "default" }
        state.$engine.withLock { $0 = .unknown }
        state.load = .failed(.machineNotRunning("default"))
        #expect(!state.hasAnswer)
        #expect(EngineUnavailable.showsEngineOff(state.engine, hasAnswer: state.hasAnswer))
        state.$engine.withLock { $0 = .running(machine: "default") }
        #expect(state.hasAnswer)
        state.$engine.withLock { $0 = .unknown }
    }
}
