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
        $0.hostClient.memoryBytes = { 16 << 30 }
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

    /// Create Default Machine is one click: the recommended machine, activated, made in place with its progress; no navigation (D-037).
    @Test func CASE_SET_18_firstRunCreateDefault() async throws {
        let opened = LockIsolated<[NavigationRequest]>([])
        let created = LockIsolated<[MachineConfig]>([])
        let world = World(scenario: .empty, delay: .zero)
        let (store, _) = store(.empty, world: world) {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
            $0.continuousClock = TestClock()
            $0.date.now = Date(timeIntervalSince1970: 0)
            $0.hostClient.memoryBytes = { 8 << 30 }
            let create = $0.machinesClient.create
            $0.machinesClient.create = { config in created.withValue { $0.append(config) }; try await create(config) }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.currentStep == .machine)
        #expect(store.state.machineLine == "None yet.")
        await store.send(.createDefaultMachine) { $0.isCreating = true }
        await store.receive(\.createFinished, timeout: .seconds(5))
        await store.receive(\.loaded)
        #expect(created.value == [MachineConfig.recommended(hostMemoryBytes: 8 << 30, activate: true)])
        #expect(opened.value.isEmpty)
        #expect(!store.state.isCreating && store.state.isDone(.machine))
        #expect(store.state.toast == "default is ready. docker commands now use it.")
        await store.send(.customizeTapped)
        await store.skipReceivedActions(strict: false)
        #expect(opened.value == [NavigationRequest(page: .machines, selection: "new?name=default")])
        await store.skipInFlightEffects(strict: false)
    }

    /// The docker commands step never prints a raw context name (ux-r1-13).
    @Test func CASE_SET_18_firstRunDockerWords() {
        var state = FirstRunFeature.State()
        state.contexts = [DeskContext(name: "desktop-linux", endpoint: "unix:///x", isCurrent: true)]
        #expect(state.dockerLine == "They go to Docker Desktop, not Colima.")
        state.contexts = [DeskContext(name: "default", endpoint: "unix:///x", isCurrent: true)]
        #expect(state.dockerLine == "They go to another Docker app, not Colima.")
        state.contexts = [DeskContext(name: "colima-work", endpoint: "unix:///x", isCurrent: true)]
        #expect(state.dockerLine == "They go to work.")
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
