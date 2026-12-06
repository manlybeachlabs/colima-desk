import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
@testable import FeatureMachines

/// A page store on the fake world of a scenario (no delay), exhaustivity off: the tests assert the facts they are about.
@MainActor
func pageStore(_ scenario: Scenario = .busy20, state: MachinesFeature.State = MachinesFeature.State(),
               tweak: @escaping (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MachinesFeature> {
    let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(10))
    let store = TestStore(initialState: state) { MachinesFeature() } withDependencies: {
        world.clients.install(into: &$0)
        $0.hostClient.memoryBytes = { 16 << 30 }
        $0.continuousClock = TestClock()
        $0.date.now = Date(timeIntervalSince1970: 1_000_000)
        tweak(&$0)
    }
    store.exhaustivity = .off
    return store
}
