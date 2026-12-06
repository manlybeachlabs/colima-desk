import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureFirstRun

/// First run's create step names the engine (D-039): Krunkit on an eligible Mac, Apple Virtualization one click away, Create waits while
/// Krunkit is not installed.
@MainActor
@Suite struct FirstRunEngineTests {
    private func store(_ capability: EngineCapability, created: LockIsolated<[MachineConfig]>) async -> TestStoreOf<FirstRunFeature> {
        let world = World(scenario: .empty, delay: .zero)
        await world.setEngineCapability(capability)
        let store = TestStore(initialState: FirstRunFeature.State()) { FirstRunFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.continuousClock = ImmediateClock()
            $0.hostClient.memoryBytes = { 16 << 30 }
            $0.date.now = Date(timeIntervalSince1970: 0)
            let create = $0.machinesClient.create
            $0.machinesClient.create = { config in created.withValue { $0.append(config) }; try await create(config) }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        await store.send(.engine(.load(refresh: false)))
        await store.receive(\.engine.loaded)
        return store
    }

    @Test func CASE_ENG_30_firstRunCreatesOnTheEngineItShows() async {
        let created = LockIsolated<[MachineConfig]>([])
        let store = await store(.eligible, created: created)
        #expect(store.state.engine.caption(hostMemoryBytes: store.state.hostMemoryBytes).contains("Lightweight engine (Krunkit)"))
        await store.send(.engine(.useVZTapped))
        await store.send(.createDefaultMachine)
        await store.receive(\.createFinished, timeout: .seconds(5))
        #expect(created.value.map(\.vmType) == [.vz])
    }

    @Test func CASE_ENG_31_firstRunWaitsForKrunkit() async {
        let created = LockIsolated<[MachineConfig]>([])
        let store = await store(.krunkitMissing, created: created)
        #expect(store.state.engine.blocked && store.state.engine.line == "Krunkit isn't installed.")
        await store.send(.createDefaultMachine)
        #expect(!store.state.isCreating && created.value.isEmpty)
        await store.send(.engine(.installTapped))
        await store.receive(\.engine.loaded, timeout: .seconds(5))
        await store.send(.createDefaultMachine)
        await store.receive(\.createFinished, timeout: .seconds(5))
        #expect(created.value.map(\.vmType) == [.krunkit])
    }
}
