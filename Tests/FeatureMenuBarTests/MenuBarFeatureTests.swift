import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMenuBar

private func machine(_ name: String, _ status: MachineStatus) -> Machine { Machine(name: name, status: status) }
private let two = [machine("default", .running), machine("work", .stopped)]

private func makeStore(_ state: MenuBarFeature.State = .init(), _ setup: @Sendable (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MenuBarFeature> {
    TestStore(initialState: state) { MenuBarFeature() } withDependencies: {
        $0.navigator = NavigatorClient(open: { _ in }, requests: { .finished })
        $0.activationPolicy = ActivationPolicyClient(apply: { _ in })
        setup(&$0)
    }
}

/// A fake `machines` client with a mutable list.
private func listOnly(_ list: @escaping @Sendable () async throws -> [Machine]) -> MachinesClient {
    var client = MachinesClient()
    client.list = list
    return client
}

private func fakeMachines(_ initial: [Machine], failStart: Bool = false) -> MachinesClient {
    let list = LockIsolated(initial)
    @Sendable func set(_ name: String, _ status: MachineStatus) { list.withValue { l in if let i = l.firstIndex(where: { $0.name == name }) { l[i].status = status } } }
    var client = MachinesClient()
    client.list = { list.value }
    client.start = { name in if failStart { throw DeskError(.commandFailed, "Colima could not start \(name)") }; set(name, .running) }
    client.stop = { name in set(name, .stopped) }
    return client
}

@MainActor
@Suite struct MenuBarFeatureTests {
    // MARK: icon
    @Test func CASE_MBR_01_iconRunning() {
        #expect(MenuBarFeature.State(phase: .loaded, machines: two).iconState == .running)
        #expect(IconState.running.accessibilityText == "Colima running")
    }

    @Test func CASE_MBR_02_iconChanging() {
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .starting)]).iconState == .changing)
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .running), machine("b", .stopping)]).iconState == .changing)
        #expect(MenuBarFeature.State(phase: .loaded, machines: two, busy: ["work"]).iconState == .changing)
        #expect(StatusIcon.firstFrame(for: .changing) == 1)
    }

    @Test func CASE_MBR_03_iconStopped() {
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .stopped)]).iconState == .stopped)
        #expect(MenuBarFeature.State(phase: .loaded).iconState == .stopped)
        #expect(MenuBarFeature.State(phase: .failed(.colimaNotInstalled)).iconState == .stopped)
    }

    @Test func CASE_MBR_04_iconError() {
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .error)]).iconState == .error)
        #expect(MenuBarFeature.State(phase: .failed(DeskError(.commandFailed, "x"))).iconState == .error)
        #expect(MenuBarFeature.State(phase: .loaded, machines: two, problems: ["work": "no"]).iconState == .error)
        // every state draws an image
        for state in IconState.allCases { #expect(StatusIcon.image(for: state, frame: 2).isTemplate) }
    }

    // MARK: rows
    @Test func CASE_MBR_05_rowsPerMachine() {
        let state = MenuBarFeature.State(phase: .loaded, machines: two)
        #expect(state.visibleMachines.map(\.name) == ["default", "work"])
        #expect(stateWord(.running) == "Running" && stateWord(.stopped) == "Stopped")
        #expect(stateWord(.starting) == "Starting…" && stateWord(.stopping) == "Stopping…")
    }

    @Test func CASE_MBR_06_startMachine() async {
        let client = fakeMachines(two)
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = client }
        await store.send(.itemTapped("work")) {
            $0.busy = ["work"]
            $0.machines[1].status = .starting
        }
        await store.receive(\.itemFinished) {
            $0.busy = []
            $0.machines[1].status = .running
        }
    }

    @Test func CASE_MBR_07_stopMachine() async {
        let client = fakeMachines(two)
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = client }
        await store.send(.itemTapped("default")) {
            $0.busy = ["default"]
            $0.machines[0].status = .stopping
        }
        await store.receive(\.itemFinished) {
            $0.busy = []
            $0.machines[0].status = .stopped
        }
    }

    @Test func CASE_MBR_08_busyRowHasNoItem() async {
        let state = MenuBarFeature.State(phase: .loaded, machines: [machine("a", .starting), machine("b", .stopped)], busy: ["b"])
        #expect(state.item(for: state.machines[0]) == .none)
        #expect(state.item(for: state.machines[1]) == .none)
        #expect(RowItem.of(.running) == .stop && RowItem.of(.stopped) == .start && RowItem.of(.error) == .start)
        let store = makeStore(state)
        await store.send(.itemTapped("a"))
        await store.send(.itemTapped("b"))
    }

    @Test func CASE_MBR_09_failureShowsError() async {
        let client = fakeMachines(two, failStart: true)
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = client }
        await store.send(.itemTapped("work")) {
            $0.busy = ["work"]
            $0.machines[1].status = .starting
        }
        await store.receive(\.itemFinished) {
            $0.busy = []
            $0.problems = ["work": "Colima could not start work"]
        }
        await store.receive(\.loaded) { $0.machines[1].status = .stopped }
        #expect(store.state.iconState == .error)
        // pressing again clears the problem and tries again
        await store.send(.itemTapped("work")) {
            $0.busy = ["work"]
            $0.problems = [:]
            $0.machines[1].status = .starting
        }
        await store.receive(\.itemFinished) {
            $0.busy = []
            $0.problems = ["work": "Colima could not start work"]
        }
        await store.receive(\.loaded) { $0.machines[1].status = .stopped }
    }

    // MARK: load
    @Test func CASE_MBR_10_loadsOnAppear() async {
        let client = fakeMachines(two)
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.loaded) {
            $0.phase = .loaded
            $0.machines = two
        }
    }

    /// a-rev-4-03: every open of the menu reads again, and the rows stay on show while it loads.
    @Test func CASE_MBR_10_reloadsOnEveryOpen() async {
        let list = LockIsolated(two)
        let store = makeStore(MenuBarFeature.State(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { list.value } }
        list.setValue([machine("default", .stopped), machine("work", .stopped)])
        await store.send(.onAppear)      // loaded already: the rows stay, no "Looking for machines…"
        #expect(store.state.phase == .loaded && store.state.machines == two)
        await store.receive(\.loaded) { $0.machines = [machine("default", .stopped), machine("work", .stopped)] }
        #expect(store.state.iconState == .stopped)
    }

    /// a-rev-4-03: a start or stop elsewhere (the window) changes the operations; the menu reloads and the icon follows.
    @Test func CASE_MBR_10_operationChangeReloads() async {
        let list = LockIsolated([machine("default", .stopped)])
        let operations = AsyncStream<[DeskOperation]>.makeStream()
        let store = makeStore(MenuBarFeature.State(phase: .loaded, machines: [machine("default", .stopped)])) {
            $0.machinesClient = listOnly { list.value }
            $0.operationsClient.updates = { operations.stream }
        }
        let task = await store.send(.startListening)
        #expect(store.state.iconState == .stopped)
        list.setValue([machine("default", .running)])
        let op = DeskOperation(kind: .start, machine: "default", state: .running, started: Date(timeIntervalSince1970: 0))
        operations.continuation.yield([op])
        await store.receive(\.operationsChanged) { $0.operationStates = [op.id: .running] }
        await store.receive(\.loaded) { $0.machines = [machine("default", .running)] }
        #expect(store.state.iconState == .running)
        operations.continuation.finish()
        await task.cancel()
    }

    @Test func CASE_MBR_10_loadsFromTheFakeWorld() async {
        let world = World(scenario: .busy20, delay: .zero)
        let store = makeStore { world.clients.install(into: &$0) }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.machines.map(\.name) == ["default", "work"])
        #expect(store.state.iconState == .running)
        // start "work" on the fake world: stopped -> running
        await store.send(.itemTapped("work"))
        await store.receive(\.itemFinished)
        #expect(store.state.machines.map(\.status) == [.running, .running])
        #expect(store.state.busy.isEmpty)
    }

    @Test func CASE_MBR_11_emptyList() async {
        let client = listOnly { [] }
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.loaded) { $0.phase = .loaded }
        #expect(store.state.machines.isEmpty && store.state.iconState == .stopped)
    }

    @Test func CASE_MBR_12_notInstalled() async {
        let client = listOnly { throw DeskError.colimaNotInstalled }
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.loaded) { $0.phase = .failed(.colimaNotInstalled) }
        #expect(store.state.notInstalled && store.state.iconState == .stopped)
    }

    @Test func CASE_MBR_13_loadFailsAndRetries() async {
        let failing = LockIsolated(true)
        let client = listOnly { if failing.value { throw DeskError(.commandFailed, "colima list failed") }; return two }
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.loaded) { $0.phase = .failed(DeskError(.commandFailed, "colima list failed")) }
        #expect(store.state.iconState == .error)
        failing.setValue(false)
        await store.send(.refreshTapped) { $0.phase = .loading }
        await store.receive(\.loaded) {
            $0.phase = .loaded
            $0.machines = two
        }
    }

    @Test func CASE_MBR_14_manyRowsCapped() async {
        let many = (1...11).map { machine("machine-\($0)", .stopped) }
        let state = MenuBarFeature.State(phase: .loaded, machines: many)
        #expect(state.visibleMachines.count == 8 && state.hiddenCount == 3)
        let long = "a-very-long-machine-name-that-keeps-going-and-going-forever"
        let short = shortened(long)
        #expect(short.count == 28 && short.contains("…") && short.hasPrefix("a-very") && short.hasSuffix("forever"))
        #expect(shortened("default") == "default")
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = makeStore(state) { $0.navigator = NavigatorClient(open: { r in opened.withValue { $0.append(r) } }, requests: { .finished }) }
        await store.send(.moreTapped)
        await store.receive(\.delegate)
        #expect(opened.value == [NavigationRequest(page: .machines)])
    }

    // MARK: open, settings, quit
    @Test func CASE_MBR_15_openAsksForWindow() async {
        let store = makeStore()
        await store.send(.openTapped)
        await store.receive(.delegate(.openWindow))
        #expect(MenuBarCommands.commands.first?.key == "o" && MenuBarCommands.commands.first?.modifiers == ["command"])
    }

    @Test func CASE_MBR_16_settingsOpensPage() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = makeStore { $0.navigator = NavigatorClient(open: { r in opened.withValue { $0.append(r) } }, requests: { .finished }) }
        await store.send(.settingsTapped)
        await store.receive(.delegate(.openWindow))
        #expect(opened.value == [NavigationRequest(page: .settings)])
    }

    @Test func CASE_MBR_17_quitAsksWhenRunning() async {
        let store = makeStore(.init(phase: .loaded, machines: two))
        await store.send(.quitTapped) { $0.quitQuestion = true }
        await store.send(.quitCancelled) { $0.quitQuestion = false }
        await store.send(.quitTapped) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(true)) { $0.stopOnQuit = true }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: true)))
        await store.send(.quitTapped) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(false)) { $0.stopOnQuit = false }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    @Test func CASE_MBR_18_quitSkipsQuestion() async {
        let store = makeStore(.init(phase: .loaded, machines: [machine("a", .stopped)]))
        await store.send(.quitTapped)
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    // MARK: dock
    @Test func CASE_MBR_19_dockPolicy() async {
        #expect(DockPolicy.forWindowCount(0) == .accessory)
        #expect(DockPolicy.forWindowCount(1) == .regular && DockPolicy.forWindowCount(3) == .regular)
        let applied = LockIsolated<[DockPolicy]>([])
        let store = makeStore { $0.activationPolicy = ActivationPolicyClient(apply: { p in applied.withValue { $0.append(p) } }) }
        await store.send(.windowCountChanged(1)) { $0.windowCount = 1 }
        await store.send(.windowCountChanged(0)) { $0.windowCount = 0 }
        #expect(applied.value == [.regular, .accessory])
    }
}
