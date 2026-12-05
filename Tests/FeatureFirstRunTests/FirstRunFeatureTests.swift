import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureFirstRun

@MainActor
private func store(_ scenario: Scenario, world: World? = nil, _ extra: (inout DependencyValues) -> Void = { _ in }) -> (TestStoreOf<FirstRunFeature>, World) {
    let world = world ?? World(scenario: scenario, delay: .zero)
    let store = TestStore(initialState: FirstRunFeature.State()) { FirstRunFeature() } withDependencies: {
        world.clients.install(into: &$0)
        $0.continuousClock = ImmediateClock()
        extra(&$0)
    }
    store.exhaustivity = .off
    return (store, world)
}

@MainActor
@Suite struct FirstRunFeatureTests {
    @Test func CASE_SET_17_firstRunColimaMissing() async throws {
        let found = LockIsolated(false)
        let (store, _) = store(.noColima) {
            $0.systemClient.colimaPath = { found.value ? "/opt/homebrew/bin/colima" : nil }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.currentStep == .colima)
        #expect(!store.state.isDone(.colima))
        // Check Again while it is still missing
        await store.send(.checkAgain)
        await store.receive(\.loaded)
        #expect(store.state.currentStep == .colima)
        #expect(!store.state.isChecking)
        // brew install colima ran
        found.setValue(true)
        await store.send(.checkAgain)
        await store.receive(\.loaded)
        #expect(store.state.isDone(.colima))
        #expect(store.state.currentStep == .machine)
    }

    @Test func CASE_SET_18_firstRunCreateDefault() async throws {
        let opened = LockIsolated<[NavigationRequest]>([])
        let (store, _) = store(.empty) {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.currentStep == .machine)
        await store.send(.createDefaultMachine)
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .machines, selection: "new")])
    }

    @Test func CASE_SET_19_firstRunSwitchAndFinish() async throws {
        // two machines exist (default running, work stopped) but the Docker context is the system's. A running one: Colima removes a
        // stopped machine's Docker context (seen on the real tools, M4r), so there is nothing to switch to on all-stopped.
        let world = World(scenario: .busy20, delay: .zero)
        try? await world.clients.context.useDocker("default")
        let (store, _) = store(.busy20, world: world)
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.currentStep == .docker)
        #expect(store.state.contextMachine == "default")
        await store.send(.switchToColima)
        await store.receive(\.contextsLoaded)
        #expect(store.state.isDone(.docker))
        #expect(store.state.currentStep == nil)
        await store.send(.finish)
        await store.finish()
        #expect(store.state.isFinished)
        #expect(try await world.clients.settings.load().firstRunDone)
    }
}
