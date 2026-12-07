import CastleDesign
import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import SwiftUI
import Testing
@testable import FeatureShell

// Case ids: docs/test-cases-shell.md (CASE-SHELL-<n> covers spec scenario shell-S<n> of docs/spec-shell.md).

private let running = Machine(name: "default", status: .running)
private let stopped = Machine(name: "work", status: .stopped)

private func container(_ name: String, health: ContainerHealth) -> Container {
    Container(id: name, name: name, image: "nginx", state: .running, status: "Up", created: Date(timeIntervalSince1970: 0), health: health)
}

private func pod(_ name: String, _ phase: String, ready: Int = 1, total: Int = 1) -> Pod {
    Pod(namespace: "default", name: name, phase: phase, ready: ready, total: total, created: Date(timeIntervalSince1970: 0))
}

/// The in-memory storage of the shared `SelectedMachine`: the state is built and the store runs on the same one.
private let storage = LockIsolated(InMemoryStorage())

/// A state with a chosen machine (built on a fresh shared storage, which `makeStore(_:)` hands to the TestStore).
private func state(_ machines: [Machine] = [running, stopped], selected: String? = "default", load: ShellFeature.MachinesLoad = .loaded) -> ShellFeature.State {
    storage.setValue(InMemoryStorage())
    return withDependencies { $0.defaultInMemoryStorage = storage.value } operation: {
        var state = ShellFeature.State(machines: machines, load: load)
        state.$selectedMachine.withLock { $0 = selected }
        // The engine state the shell would have written for this state (unknown until the first read).
        let engine = load == .loaded ? EngineState.derive(machines: machines, selected: selected, operations: [], now: .distantPast) : .unknown
        state.$engineState.withLock { $0 = engine }
        return state
    }
}

@MainActor
private func makeStore(_ initial: ShellFeature.State, _ dependencies: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<ShellFeature> {
    let shared = storage.value
    return TestStore(initialState: initial) { ShellFeature() } withDependencies: {
        $0.defaultInMemoryStorage = shared
        $0.date = .constant(Date(timeIntervalSince1970: 1_000_000))
        // No current Docker context by default: the target stays unknown (nil) and nothing is sent for it.
        $0.contextClient.dockerContexts = { [] }
        // No stored docker choice (T7) unless a test sets one; nothing is written back or remembered unless asked.
        $0.contextClient.chosenDocker = { nil }
        $0.contextClient.rememberDocker = { _ in }
        $0.diagnosticsClient.appendLog = { _ in }
        dependencies(&$0)
    }
}

@MainActor
@Suite(.serialized)
struct ShellFeatureTests {
    @Test func CASE_SHELL_01_sidebarGroups() {
        #expect(SidebarGroup.allCases.map(\.title) == ["Docker", "Kubernetes", "Colima", "General"])
        #expect(SidebarGroup.docker.items == [.containers, .volumes, .images, .networks])
        #expect(SidebarGroup.kubernetes.items == [.pods, .services])
        #expect(SidebarGroup.linux.items == [.machines])
        #expect(SidebarGroup.general.items == [.monitor, .commands])
        #expect(SidebarItem.settings.group == nil)
        // About sits at the foot just above Settings (D-041, CASE-SHELL-54).
        #expect(SidebarItem.about.group == nil && SidebarItem.allCases.suffix(2) == [.about, .settings])
        #expect(SidebarItem.about.title == "About" && SidebarItem.about.symbol == "info.circle" && SidebarItem.about.page == .about)
        #expect(SidebarItem.allCases.allSatisfy { !$0.symbol.isEmpty && !$0.title.isEmpty })
        #expect(SidebarItem.monitor.title == "Activity Monitor")
        #expect(Set(SidebarItem.allCases.map(\.page)) == Set(Page.allCases))
    }

    @Test func CASE_SHELL_02_selectItem() async {
        let store = makeStore(state())
        await store.send(.sidebarSelected(.images)) { $0.selection = .images }
        #expect(store.state.page == .images)
        await store.send(.sidebarSelected(.services)) { $0.selection = .services }
        #expect(store.state.page == .kubernetes)
    }

    /// m3-rev-4-09: the menu item binds the chord the shared command list names (Control-Command-S as OrbStack and macOS, D-042 B3, shell-S03; live: flow sidebar-shortcut).
    @Test func CASE_SHELL_03_toggleSidebarChordMatchesTheList() throws {
        let listed = try #require(ShellCommands.commands.first { $0.id == ShellCommands.toggleSidebar })
        let menu = ShellCommands.toggleSidebarShortcut
        #expect(menu.modifiers == [.command, .control])
        #expect(listed.modifiers == ["command", "control"] && listed.key == String(menu.key.character))
    }

    @Test func CASE_SHELL_03_shortcuts() {
        #expect(SidebarItem.allCases.map(\.shortcutKey) == ["1", "2", "3", "4", "5", "6", "7", "8", "9", "", ","])
        #expect(SidebarItem.about.helpText == "About" && SidebarItem.images.helpText == "Images (⌘3)")
        #expect(ShellCommands.commands.count == SidebarItem.allCases.count + 1)
        #expect(ShellCommands.commands.first?.id == "shell-go-containers")
        #expect(ShellCommands.commands.allSatisfy { $0.menu == .view && ($0.key != nil) == ($0.id != ShellCommands.goCommand(.about)) })
        #expect(Set(ShellCommands.commands.map(\.id)).count == ShellCommands.commands.count)
        #expect(ShellCommands.item(forCommand: "shell-go-pods") == .pods)
        #expect(ShellCommands.item(forCommand: "shell-go-nothing") == nil)
        #expect(ShellCommands.item(forCommand: "other") == nil)
    }

    @Test func CASE_SHELL_03_menuCommands() async {
        let store = makeStore(state())
        for item in SidebarItem.allCases.reversed() {
            await store.send(.menuCommand(ShellCommands.goCommand(item))) { $0.selection = item }
        }
        await store.send(.menuCommand("shell-go-nothing"))
        await store.send(.menuCommand(ShellCommands.goCommand(.settings))) { $0.selection = .settings }
    }

    @Test func CASE_SHELL_04_hideSidebar() async {
        let store = makeStore(state())
        await store.send(.hideSidebarTapped) { $0.sidebarVisible = false }
        await store.send(.showSidebarTapped) { $0.sidebarVisible = true }
        await store.send(.sidebarVisibilityChanged(false)) { $0.sidebarVisible = false }
        await store.send(.menuCommand(ShellCommands.toggleSidebar)) { $0.sidebarVisible = true }
        await store.send(.menuCommand(ShellCommands.toggleSidebar)) { $0.sidebarVisible = false }
    }

    @Test func CASE_SHELL_05_defaultFirst() async {
        let store = makeStore(state([], selected: nil, load: .loading)) {
            $0.machinesClient.list = { [stopped, running] }
            $0.containersClient.list = { _ in [container("a", health: .unhealthy), container("b", health: .healthy), container("c", health: .unhealthy)] }
            $0.navigator.requests = { .finished }
            $0.operationsClient.updates = { .finished }
        }
        await store.send(.onAppear)
        await store.receive(\.machinesLoaded) {
            $0.machines = [stopped, running]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "default" }
            $0.$engineState.withLock { $0 = .running(machine: "default") }
        }
        await store.receive(\.badgesLoaded) { $0.unhealthyContainers = 2 }
        #expect(store.state.pickerTitle == "default")
        #expect(store.state.badge(.containers) == 2)
    }

    @Test func CASE_SHELL_06_firstRunning() {
        let alpha = Machine(name: "alpha", status: .stopped), beta = Machine(name: "beta", status: .running)
        #expect(ShellFeature.State.pick([alpha, beta], keeping: nil) == "beta")
        #expect(ShellFeature.State.pick([alpha, Machine(name: "gamma", status: .stopped)], keeping: nil) == "alpha")
        #expect(ShellFeature.State.pick([alpha, beta, Machine(name: "default", status: .stopped)], keeping: nil) == "default")
        #expect(ShellFeature.State.pick([], keeping: "gone") == nil)
    }

    @Test func CASE_SHELL_07_keepsChoice() async {
        let store = makeStore(state([running, stopped], selected: "work")) { $0.containersClient.list = { _ in [] } }
        await store.send(.machinesLoaded(.success([running, stopped])))
        await store.receive(\.badgesLoaded)      // work is stopped: no badge calls
        await store.send(.machinesLoaded(.success([running]))) {
            $0.machines = [running]
            $0.$selectedMachine.withLock { $0 = "default" }
            $0.$engineState.withLock { $0 = .running(machine: "default") }
        }
        await store.receive(\.badgesLoaded)
    }

    @Test func CASE_SHELL_08_switchMachine() async {
        let clock = TestClock()
        let other = Machine(name: "work", status: .running)
        let store = makeStore(state([running, other])) {
            $0.continuousClock = clock
            $0.containersClient.list = { machine in machine == "work" ? [container("x", health: .unhealthy)] : [] }
        }
        await store.send(.pickerTapped) { $0.pickerPresented = true }
        await store.send(.machinePicked("work")) {
            $0.pickerPresented = false
            $0.$selectedMachine.withLock { $0 = "work" }
            $0.$engineState.withLock { $0 = .running(machine: "work") }
            $0.toast = "Showing work"
        }
        await store.receive(\.badgesLoaded) { $0.unhealthyContainers = 1 }
        await store.send(.machinePicked("work"))       // the same machine: nothing
        await store.send(.machinePicked("missing"))    // not in the list: nothing
        await clock.advance(by: ShellFeature.toastDuration)
        await store.receive(\.toastExpired) { $0.toast = nil }
    }

    @Test func CASE_SHELL_09_pickerRows() async {
        #expect(MachineStatus.allCases.map(\.word) == ["Running", "Stopped", "Starting", "Stopping", "Error"])
        #expect(MachineStatus.running.tone == .green && MachineStatus.error.tone == .red && MachineStatus.starting.tone == .orange && MachineStatus.stopped.tone == .gray)
        let store = makeStore(state())
        #expect(store.state.pickerTitle == "default")
        await store.send(.pickerTapped) { $0.pickerPresented = true }
        await store.send(.pickerPresentationChanged(false)) { $0.pickerPresented = false }
        await store.send(.pickerTapped) { $0.pickerPresented = true }
        await store.send(.manageMachinesTapped) {
            $0.pickerPresented = false
            $0.selection = .machines
        }
        #expect(ShellSurfaces.surfaces.count >= 10)
    }

    @Test func CASE_SHELL_10_noMachine() async {
        let store = makeStore(state([], selected: nil, load: .loading))
        #expect(store.state.pickerTitle == "Loading…")
        await store.send(.machinesLoaded(.success([]))) {
            $0.load = .loaded
            $0.$engineState.withLock { $0 = .noMachine }
        }
        await store.receive(\.badgesLoaded)
        #expect(store.state.pickerTitle == "No machine")
        await store.send(.pickerTapped) { $0.pickerPresented = true }
        await store.send(.newMachineTapped) {
            $0.pickerPresented = false
            $0.selection = .machines
        }
    }

    @Test func CASE_SHELL_11_noColima() async {
        let store = makeStore(state(load: .loading))
        await store.send(.machinesLoaded(.failure(.colimaNotInstalled))) {
            $0.machines = []
            $0.load = .failed(.colimaNotInstalled)
            $0.$engineState.withLock { $0 = .noColima }
        }
        #expect(store.state.pickerTitle == "Colima not installed")
    }

    @Test func CASE_SHELL_12_retry() async {
        let failure = DeskError(.commandFailed, "boom")
        let store = makeStore(state([], selected: nil, load: .loading)) {
            $0.machinesClient.list = { [running] }
            $0.containersClient.list = { _ in [] }
        }
        await store.send(.machinesLoaded(.failure(failure))) {
            $0.load = .failed(failure)
            $0.$engineState.withLock { $0 = .unavailable(failure) }
        }
        #expect(store.state.pickerTitle == "Machines unavailable")
        await store.send(.retryTapped) { $0.load = .loading }
        await store.receive(\.machinesLoaded) {
            $0.machines = [running]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "default" }
            $0.$engineState.withLock { $0 = .running(machine: "default") }
        }
        await store.receive(\.badgesLoaded)
    }

    @Test func CASE_SHELL_13_containersBadge() async {
        let store = makeStore(state()) {
            $0.containersClient.list = { _ in (0..<5).map { container("c\($0)", health: $0 < 3 ? .unhealthy : .starting) } }
        }
        await store.send(.machinesLoaded(.success([running, stopped])))
        await store.receive(\.badgesLoaded) { $0.unhealthyContainers = 3 }
        #expect(store.state.badge(.containers) == 3)
        await store.send(.machinesLoaded(.failure(.colimaNotInstalled))) {
            $0.machines = []
            $0.load = .failed(.colimaNotInstalled)
            $0.unhealthyContainers = 0
            $0.$engineState.withLock { $0 = .noColima }
        }
    }

    @Test func CASE_SHELL_14_machinesBadge() {
        let s = state([running, Machine(name: "x", status: .error), Machine(name: "y", status: .error), stopped])
        #expect(s.badge(.machines) == 2)
        #expect(s.badge(.images) == 0)
    }

    @Test func CASE_SHELL_15_podsBadge() async {
        let kube = Machine(name: "default", status: .running, kubernetes: true)
        let store = makeStore(state([kube])) {
            $0.containersClient.list = { _ in [] }
            $0.kubeClient.pods = { _, _ in
                [pod("ok", "Running"), pod("half", "Running", ready: 1, total: 2), pod("wait", "Pending", ready: 0), pod("crash", "CrashLoopBackOff", ready: 0), pod("job", "Succeeded", ready: 0)]
            }
        }
        await store.send(.machinesLoaded(.success([kube])))
        await store.receive(\.badgesLoaded) { $0.podsNotRunning = 3 }
        #expect(store.state.badge(.pods) == 3)
        // Without Kubernetes no pod call is made (kubeClient.pods would be called otherwise and counted).
        let plain = makeStore(state([running])) { $0.containersClient.list = { _ in [] } }
        await plain.send(.machinesLoaded(.success([running])))
        await plain.receive(\.badgesLoaded)
    }

    @Test func CASE_SHELL_16_navigate() async {
        let store = makeStore(state([running, stopped]))
        await store.send(.navigated(NavigationRequest(page: .containers, selection: "abc", machine: "work"))) {
            $0.$selectedMachine.withLock { $0 = "work" }
            $0.$engineState.withLock { $0 = .stopped(machine: "work", otherRunning: "default") }
        }
        await store.receive(\.badgesLoaded)
        await store.send(.navigated(NavigationRequest(page: .volumes, machine: "work"))) { $0.selection = .volumes }
        await store.send(.navigated(NavigationRequest(page: .machines, selection: "work"))) { $0.selection = .machines }
    }

    @Test func CASE_SHELL_17_services() async {
        let store = makeStore(state())
        await store.send(.navigated(NavigationRequest(page: .kubernetes, selection: "services/default/web"))) { $0.selection = .services }
        await store.send(.navigated(NavigationRequest(page: .kubernetes, selection: "pods/default/api"))) { $0.selection = .pods }
        await store.send(.navigated(NavigationRequest(page: .kubernetes)))      // already on Pods
        #expect(SidebarItem.allCases.filter { $0 != .services }.allSatisfy { SidebarItem.item(for: NavigationRequest(page: $0.page)) == $0 })
    }

    @Test func CASE_SHELL_18_operationsReload() async {
        let starting = Machine(name: "work", status: .starting), started = Machine(name: "work", status: .running)
        let id = UUID()
        let answers = LockIsolated([[running, starting], [running, started]])
        let store = makeStore(state([running, stopped])) {
            $0.machinesClient.list = { answers.withValue { $0.removeFirst() } }
            $0.containersClient.list = { _ in [] }
        }
        let t = Date(timeIntervalSince1970: 0)
        let op1 = DeskOperation(id: id, kind: .start, machine: "work", state: .running, started: t)
        await store.send(.operationsChanged([op1])) {
            $0.operations = [op1]
            $0.operationStates = [id: .running]
        }
        await store.receive(\.machinesLoaded) { $0.machines = [running, starting] }
        await store.receive(\.badgesLoaded)
        // Progress only: no reload.
        let op2 = DeskOperation(id: id, kind: .start, machine: "work", progress: ["booting"], state: .running, started: t)
        await store.send(.operationsChanged([op2])) { $0.operations = [op2] }
        let op3 = DeskOperation(id: id, kind: .start, machine: "work", state: .succeeded, started: t)
        await store.send(.operationsChanged([op3])) {
            $0.operations = [op3]
            $0.operationStates = [id: .succeeded]
        }
        await store.receive(\.machinesLoaded) { $0.machines = [running, started] }
        await store.receive(\.badgesLoaded)
    }

    /// A0 (machine-ux): the baseline producer of the shared engine state follows the machines, the picked machine and the operations.
    @Test func CASE_SHELL_40_engineStateFollowsMachines() async {
        let store = makeStore(state([], selected: nil, load: .loading)) { $0.containersClient.list = { _ in [] } }
        #expect(store.state.engineState == .unknown)
        let off = Machine(name: "default", status: .stopped)
        await store.send(.machinesLoaded(.success([off]))) {
            $0.machines = [off]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "default" }
            $0.$engineState.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        }
        await store.receive(\.badgesLoaded)
        let id = UUID(), started = Date(timeIntervalSince1970: 1_000_000 - 12)
        let start = DeskOperation(id: id, kind: .start, machine: "default", state: .running, started: started, steps: [OperationStep(step: .docker, status: .running)])
        let now = Date(timeIntervalSince1970: 1_000_000)
        store.dependencies.machinesClient.list = { [off] }
        await store.send(.operationsChanged([start])) {
            $0.operations = [start]
            $0.operationStates = [id: .running]
            $0.$engineState.withLock { $0 = .starting(machine: "default", progress: OperationProgress(start, now: now)) }
        }
        #expect(store.state.engineState.progress?.line == "Starting Docker… 0:12")
        await store.receive(\.machinesLoaded)     // still stopped in Colima's list: still starting
        await store.receive(\.badgesLoaded)
        let on = Machine(name: "default", status: .running)
        var done = start
        done.state = .succeeded
        store.dependencies.machinesClient.list = { [on] }
        await store.send(.operationsChanged([done])) {
            $0.operations = [done]
            $0.operationStates = [id: .succeeded]
            $0.$engineState.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        }
        await store.receive(\.machinesLoaded) {
            $0.machines = [on]
            $0.$engineState.withLock { $0 = .running(machine: "default") }
        }
        await store.receive(\.badgesLoaded)
    }

    @Test func CASE_SHELL_19_toast() async {
        let clock = TestClock()
        let store = makeStore(state()) { $0.continuousClock = clock }
        await store.send(.showToast("One")) { $0.toast = "One" }
        await clock.advance(by: .seconds(2))
        await store.send(.showToast("Two")) { $0.toast = "Two" }
        await clock.advance(by: .seconds(2))      // the first timer was replaced: nothing yet
        await clock.advance(by: .seconds(1))
        await store.receive(\.toastExpired) { $0.toast = nil }
    }

    @Test func CASE_SHELL_20_busyWorld() async {
        let world = World(scenario: .busy20, delay: .zero, tick: .milliseconds(10))
        let navigator = Navigator()
        let store = TestStore(initialState: ShellFeature.State()) { ShellFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.navigator = navigator.client
            $0.date = .constant(Date(timeIntervalSince1970: 1_000_000))
            $0.diagnosticsClient.appendLog = { _ in }
        }
        store.exhaustivity = .off
        let listening = await store.send(.startListening)
        let task = await store.send(.onAppear)
        await store.receive(\.machinesLoaded, timeout: .seconds(5))
        #expect(store.state.selectedMachine == "default")
        #expect(store.state.machines.map(\.name) == ["default", "work"])
        await store.receive(\.badgesLoaded, timeout: .seconds(5))
        // Another page asks for the Volumes page: the shell listens.
        try? await Task.sleep(for: .milliseconds(50))
        navigator.open(NavigationRequest(page: .volumes))
        await store.receive(\.navigated, timeout: .seconds(5))
        #expect(store.state.selection == .volumes)
        await task.cancel()
        await listening.cancel()
    }

    /// a-rev-4-01: the listeners belong to `startListening` (the root sends it at launch), not to the page's appearance: a request made while
    /// first run shows still reaches the shell.
    @Test func CASE_SHELL_21_listensWithoutThePage() async {
        let navigator = Navigator()
        let store = makeStore(state()) { $0.navigator = navigator.client; $0.operationsClient.updates = { .finished } }
        let listening = await store.send(.startListening)
        try? await Task.sleep(for: .milliseconds(50))
        navigator.open(NavigationRequest(page: .machines, selection: "new"))
        await store.receive(\.navigated, timeout: .seconds(5)) { $0.selection = .machines }
        await listening.cancel()
    }

    /// a-rev-4-04: the saved default machine is the picker's first choice (S10 of Settings).
    @Test func CASE_SHELL_22_savedDefaultMachine() async {
        let alpha = Machine(name: "alpha", status: .stopped), work = Machine(name: "work", status: .running), plain = Machine(name: "default", status: .running)
        #expect(ShellFeature.State.pick([alpha, work, plain], keeping: nil, defaultMachine: "work") == "work")
        #expect(ShellFeature.State.pick([alpha, work, plain], keeping: nil, defaultMachine: "gone") == "default")
        #expect(ShellFeature.State.pick([alpha, work, plain], keeping: "alpha", defaultMachine: "work") == "alpha")
        let store = makeStore(state([], selected: nil, load: .loading)) {
            $0.machinesClient.list = { [plain, work] }
            $0.containersClient.list = { _ in [] }
        }
        await store.send(.settingsApplied(defaultMachine: "work", refreshSeconds: 0)) { $0.defaultMachine = "work" }
        await store.send(.machinesLoaded(.success([plain, work]))) {
            $0.machines = [plain, work]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "work" }
            $0.$engineState.withLock { $0 = .running(machine: "work") }
        }
        await store.receive(\.badgesLoaded)
    }

    /// a-rev-4-05: the saved refresh interval reads the machines again that often.
    @Test func CASE_SHELL_23_refreshInterval() async {
        let clock = TestClock()
        let reads = LockIsolated(0)
        let store = makeStore(state()) {
            $0.continuousClock = clock
            $0.machinesClient.list = { reads.withValue { $0 += 1 }; return [running, stopped] }
            $0.containersClient.list = { _ in [] }
        }
        await store.send(.settingsApplied(defaultMachine: nil, refreshSeconds: 5)) { $0.refreshSeconds = 5 }
        await clock.advance(by: .seconds(5))
        await store.receive(\.refreshTick)
        await store.receive(\.machinesLoaded)
        await store.receive(\.badgesLoaded)
        #expect(reads.value == 1)
        await store.send(.settingsApplied(defaultMachine: nil, refreshSeconds: 0)) { $0.refreshSeconds = 0 }      // off: the timer ends
        await clock.advance(by: .seconds(30))
        #expect(reads.value == 1)
    }

    // MARK: machine-ux A2: where docker commands go, the opening rule, start on open

    /// T2, M10: docker uses `default`, the picker shows `work`: the toolbar says they differ; Use work switches the Docker context to
    /// `colima-work`, the target follows and the toast says it in plain words.
    @Test func CASE_SHELL_41_dockerTargetDiffersAndUse() async {
        let clock = TestClock()
        let work = Machine(name: "work", status: .running)
        let current = LockIsolated("colima")
        let used = LockIsolated([String]())
        // As the live client: every switch stores the choice (T7), a seen context is remembered.
        let chosen = LockIsolated<String?>(nil)
        let store = makeStore(state([running, work], selected: "work")) {
            $0.continuousClock = clock
            $0.contextClient.dockerContexts = { [DeskContext(name: "colima", endpoint: "unix:///a", isCurrent: current.value == "colima"),
                                                 DeskContext(name: "colima-work", endpoint: "unix:///b", isCurrent: current.value == "colima-work")] }
            $0.contextClient.useDocker = { name in used.withValue { $0.append(name) }; current.setValue(name); chosen.setValue(name) }
            $0.contextClient.chosenDocker = { chosen.value }
            $0.contextClient.rememberDocker = { chosen.setValue($0) }
            $0.contextClient.kubeContexts = { [] }
            $0.containersClient.list = { _ in [] }
        }
        #expect(!store.state.pickerTargetDiffers)      // unknown: nothing said
        // The stored choice (T7) and the shell's context list change along: checked at the end (DockerTargetShellTests covers them).
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.dockerTargetLoaded(DockerTarget(contextName: "colima"))) {
            $0.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
        }
        #expect(store.state.pickerTargetDiffers && !store.state.pickerTargetSame)
        #expect(store.state.dockerTarget?.words == "default")
        await store.send(.useForDockerTapped("work")) { $0.dockerSwitching = true }
        await store.receive(\.dockerSwitched) {
            $0.dockerSwitching = false
            // (the shared target already holds the read that follows: shared state is one value for the whole test)
            $0.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima-work", chosen: "colima-work", contexts: ["colima", "colima-work"]) }
            $0.toast = "docker commands now go to work."
        }
        await store.receive(\.dockerTargetLoaded)
        #expect(used.value == ["colima-work"] && chosen.value == "colima-work" && store.state.dockerChoice == "colima-work")
        #expect(store.state.pickerTargetSame && !store.state.pickerTargetDiffers)
        // The same-state chip's own element reads the sentence (EV3-04, id shell-docker-same).
        #expect(DockerTargetLine.sameLabel(store.state.dockerTarget?.words ?? "") == "docker commands use work")
        await store.send(.useForDockerTapped("work"))       // already the target: nothing
        await clock.advance(by: ShellFeature.toastDuration)
        await store.receive(\.toastExpired) { $0.toast = nil }
    }

    /// M24, shell-S05: with nothing chosen before and no saved choice, the app opens on the machine docker uses (a running `work`), not
    /// on a stopped `default`; the target is read before the machines so the first read can use it.
    @Test func CASE_SHELL_42_opensOnDockersMachine() async {
        let off = Machine(name: "default", status: .stopped), work = Machine(name: "work", status: .running)
        #expect(ShellFeature.State.pick([off, work], keeping: nil, dockerMachine: "work") == "work")
        #expect(ShellFeature.State.pick([off, work], keeping: nil, defaultMachine: "default", dockerMachine: "work") == "default")
        #expect(ShellFeature.State.pick([off, work], keeping: nil, dockerMachine: "gone") == "default")
        let store = makeStore(state([], selected: nil, load: .loading)) {
            $0.machinesClient.list = { [off, work] }
            $0.contextClient.dockerContexts = { [DeskContext(name: "colima-work", endpoint: "unix:///b", isCurrent: true)] }
            $0.containersClient.list = { _ in [] }
        }
        // Both answers come from one effect, back to back: the shared values are checked at the end.
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.onAppear)
        await store.receive(\.dockerTargetLoaded)
        await store.receive(\.machinesLoaded)
        await store.receive(\.badgesLoaded)
        #expect(store.state.dockerTarget == DockerTarget(contextName: "colima-work", chosen: "colima-work", contexts: ["colima-work"]))
        #expect(store.state.selectedMachine == "work")
        #expect(store.state.engineState == .running(machine: "work"))
    }

    /// T12, M02: start on open on; the opening machine `default` is stopped: the first read starts it and the engine says starting in the
    /// same step (never a stopped frame, also before the settings are read).
    @Test func CASE_SHELL_43_startOnOpen() async {
        let off = Machine(name: "default", status: .stopped), on = Machine(name: "default", status: .running)
        let started = LockIsolated([String]())
        let clock = TestClock()
        var initial = state([], selected: nil, load: .loading)
        initial.openStart = .waitingForSettings
        let store = makeStore(initial) {
            $0.continuousClock = clock
            $0.machinesClient.list = { [on] }
            // The start takes a while (the test clock): the starting state is seen before it returns.
            $0.machinesClient.start = { name in started.withValue { $0.append(name) }; try await clock.sleep(for: .seconds(30)) }
            $0.containersClient.list = { _ in [] }
        }
        // The machines come before the settings: stopped is not shown yet.
        await store.send(.machinesLoaded(.success([off]))) {
            $0.machines = [off]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "default" }
        }
        #expect(store.state.engineState == .unknown)
        await store.receive(\.badgesLoaded)
        let now = Date(timeIntervalSince1970: 1_000_000)
        await store.send(.startOnOpenDecided(true)) {
            $0.openStart = .done
            $0.openStartMachine = "default"
            $0.openStartAt = now
            $0.$engineState.withLock {
                $0 = .starting(machine: "default", progress: OperationProgress(DeskOperation(kind: .start, machine: "default", state: .running, started: now), now: now))
            }
        }
        // The start returns, the machines are read: running (the reload follows at once, so the shared value is checked at the end).
        store.exhaustivity = .off(showSkippedAssertions: false)
        await clock.advance(by: .seconds(30))
        await store.receive(\.openStartFinished) { $0.openStartReturned = true }
        await store.receive(\.machinesLoaded) {
            $0.machines = [on]
            $0.openStartReturned = false
            $0.openStartMachine = nil
            $0.openStartAt = nil
        }
        await store.receive(\.badgesLoaded)
        #expect(store.state.engineState == .running(machine: "default"))
        #expect(started.value == ["default"])
    }

    /// T12: the settings come first (the usual order): the machines read that finds `default` stopped starts it in that same step.
    @Test func CASE_SHELL_44_startOnOpenSettingsFirst() async {
        let off = Machine(name: "default", status: .stopped)
        let started = LockIsolated([String]())
        let clock = TestClock()
        var initial = state([], selected: nil, load: .loading)
        initial.openStart = .waitingForSettings
        let store = makeStore(initial) {
            $0.continuousClock = clock
            $0.machinesClient.list = { [Machine(name: "default", status: .running)] }
            $0.machinesClient.start = { name in started.withValue { $0.append(name) }; try await clock.sleep(for: .seconds(30)) }
            $0.containersClient.list = { _ in [] }
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.startOnOpenDecided(true)) { $0.openStart = .armed }
        #expect(store.state.engineState == .unknown)
        await store.send(.machinesLoaded(.success([off]))) {
            $0.openStart = .done
            $0.openStartMachine = "default"
        }
        #expect(store.state.engineState.isBusy && store.state.engineState.machine == "default")
        await clock.advance(by: .seconds(30))
        await store.receive(\.openStartFinished)
        #expect(started.value == ["default"])
    }

    /// T12, live ordering (gate eea0fe3, launch-start-default over the fake binaries): the settings come after the first read, the start
    /// returns and an operations update (the finished start) arrives before the machines are read again. The engine stays starting with
    /// the stale stopped read in every one of those steps; the read after the start ends it.
    @Test func CASE_SHELL_47_startOnOpenLiveOrderingNeverStopped() async {
        let off = Machine(name: "default", status: .stopped), on = Machine(name: "default", status: .running)
        let clock = TestClock()
        let startReturned = LockIsolated(false)
        var initial = state([], selected: nil, load: .loading)
        initial.openStart = .waitingForSettings
        let store = makeStore(initial) {
            $0.continuousClock = clock
            // The read after the start takes a moment (the test clock), so updates can come in between; it then says running.
            $0.machinesClient.list = {
                guard startReturned.value else { return [off] }
                try await clock.sleep(for: .seconds(1))
                return [on]
            }
            $0.machinesClient.start = { _ in startReturned.setValue(true) }
            $0.containersClient.list = { _ in [] }
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        var seen: [EngineState] = []
        await store.send(.machinesLoaded(.success([off])))
        seen.append(store.state.engineState)
        await store.send(.startOnOpenDecided(true))
        seen.append(store.state.engineState)
        // The start returned; the machines read it asks for is still out (the last read said stopped).
        await store.receive(\.openStartFinished)
        seen.append(store.state.engineState)
        let finished = DeskOperation(kind: .start, machine: "default", state: .succeeded, started: Date(timeIntervalSince1970: 1_000_000))
        await store.send(.operationsChanged([finished]))
        seen.append(store.state.engineState)
        // The live start can return before Colima lists the machine as starting: a read that still says stopped keeps "starting".
        await store.send(.machinesLoaded(.success([off])))
        seen.append(store.state.engineState)
        await store.send(.refreshTick)
        await clock.advance(by: .seconds(1))
        await store.skipReceivedActions()
        seen.append(store.state.engineState)
        #expect(!seen.contains { if case .stopped = $0 { true } else { false } }, "a stopped frame: \(seen)")
        #expect(store.state.engineState == .running(machine: "default"))
        #expect(store.state.openStartMachine == nil)
    }

    /// D-037 (found on the real Colima): during the first create, docker still goes to Docker Desktop's `default` context; the toolbar
    /// never says "docker uses another Docker app · Use default" for a machine that is not up yet (it becomes docker's target by itself).
    /// Once it runs and no create or start is in flight, a real difference shows again.
    @Test func CASE_SHELL_48_noUseForAMachineBeingCreated() {
        let creating = Machine(name: "default", status: .starting)
        var s = state([creating], selected: "default")
        s.$dockerTarget.withLock { $0 = DockerTarget(contextName: "default") }   // Docker Desktop, not Colima
        s.operations = [DeskOperation(kind: .create, machine: "default", state: .running)]
        #expect(!s.pickedCanServeDocker)
        #expect(!s.pickerTargetDiffers)
        // Colima lists the machine as running before the create ends (Docker and the context come last): still nothing.
        s.machines = [Machine(name: "default", status: .running)]
        #expect(!s.pickerTargetDiffers)
        // A stopped machine is never offered either.
        s.operations = []
        s.machines = [Machine(name: "default", status: .stopped)]
        #expect(!s.pickerTargetDiffers)
        // Up and idle, docker still elsewhere: the real difference shows with Use.
        s.machines = [Machine(name: "default", status: .running)]
        #expect(s.pickerTargetDiffers && s.pickedCanServeDocker)
    }

    /// r2-layout: the docker notice is one quiet chip after the picker (">_ Docker Desktop", an amber dot), which opens a popover with the
    /// sentence and "Use <machine> for docker commands"; no inline Use button; using it closes the popover. The pages that draw the toolbar row.
    @Test func CASE_SHELL_53_quietDockerChipAndPopover() async {
        var initial = state([running], selected: "default")
        initial.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }   // docker already uses default
        let store = makeStore(initial)
        await store.send(.dockerChipTapped) { $0.dockerPopoverPresented = true }
        await store.send(.dockerPopoverPresentationChanged(false)) { $0.dockerPopoverPresented = false }
        await store.send(.dockerChipTapped) { $0.dockerPopoverPresented = true }
        // Use for the machine docker already uses: the popover closes, nothing switches.
        await store.send(.useForDockerTapped("default")) { $0.dockerPopoverPresented = false }
        // The chip's words are short: where docker points; the popover says the whole sentence.
        // EV2-03 and the owner's rule (T7): a context that is not Colima's reads "not Colima", never another app's name.
        #expect(DockerTarget(contextName: "desktop-linux").words == "not Colima")
        #expect(DockerTarget(contextName: "orbstack").words == "not Colima")
        #expect(DockerTargetLine.short(DockerTarget(contextName: "default").words) == "not Colima")
        #expect(DockerTargetLine.short("work") == "work")
        #expect(DockerTargetPopover.sentence(target: DockerTarget(contextName: "desktop-linux"), picked: "default")
                == "docker commands in Terminal don't use Colima. This page shows what runs on default.")
        #expect(DockerTargetPopover.sentence(target: DockerTarget(contextName: "colima-work"), picked: "default").hasPrefix("docker commands in Terminal use the machine work"))
        // Every page but Settings draws the one toolbar row (Activity Monitor and Commands too, POL-06); Settings keeps the shell's row.
        #expect(SidebarItem.allCases.filter(\.ownsToolbar) == [.containers, .volumes, .images, .networks, .pods, .services, .machines, .monitor, .commands, .about])
        #expect(SidebarItem.allCases.filter(\.showsPickerInToolbar) == [.containers, .volumes, .images, .networks, .pods, .services, .monitor, .commands])
    }

    /// T12: start on open off (the setting, `--start-default off`, or first run showing): nothing starts, the engine says stopped.
    @Test func CASE_SHELL_45_startOnOpenOff() async {
        let off = Machine(name: "default", status: .stopped)
        var initial = state([], selected: nil, load: .loading)
        initial.openStart = .waitingForSettings
        let store = makeStore(initial) {
            $0.machinesClient.start = { _ in Issue.record("start on open is off: nothing may start") }
            $0.containersClient.list = { _ in [] }
        }
        await store.send(.startOnOpenDecided(false)) { $0.openStart = .done }
        await store.send(.machinesLoaded(.success([off]))) {
            $0.machines = [off]
            $0.load = .loaded
            $0.$selectedMachine.withLock { $0 = "default" }
            $0.$engineState.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        }
        await store.receive(\.badgesLoaded)
        // A running machine is never started again.
        let store2 = makeStore({ var s = state([], selected: nil, load: .loading); s.openStart = .armed; return s }()) {
            $0.machinesClient.start = { _ in Issue.record("already running: nothing may start") }
            $0.containersClient.list = { _ in [] }
        }
        store2.exhaustivity = .off(showSkippedAssertions: false)
        await store2.send(.machinesLoaded(.success([running]))) { $0.openStart = .done }
        #expect(store2.state.engineState == .running(machine: "default"))
    }

    /// Live finding (scenario error): a failed machines read never leaves the engine unknown, so pages have something to show;
    /// Colima missing is its own state.
    @Test func CASE_SHELL_46_failedReadLeavesUnknown() async {
        let failure = DeskError(.commandFailed, "colima list failed")
        let store = makeStore(state([], selected: nil, load: .loading)) { $0.containersClient.list = { _ in [] } }
        #expect(store.state.engineState == .unknown)
        await store.send(.machinesLoaded(.failure(failure))) {
            $0.load = .failed(failure)
            $0.$engineState.withLock { $0 = .unavailable(failure) }
        }
        await store.send(.machinesLoaded(.failure(.colimaNotInstalled))) {
            $0.load = .failed(.colimaNotInstalled)
            $0.$engineState.withLock { $0 = .noColima }
        }
        #expect(EngineState.derive(machines: nil, loadError: failure, selected: "default", operations: [], now: .distantPast) == .unavailable(failure))
    }

    // MARK: Help menu (parity B4) and words

    @Test func CASE_SHELL_49_helpMenuItemsAndLinks() async throws {
        let project = try #require(URL(string: "https://example.com/desk"))
        // Every item shows: the project's home is the shared Brand's repo (D-041); a test build's DeskProjectURL only overrides it.
        #expect(HelpItem.shown(project: nil) == HelpItem.allCases)
        #expect(HelpItem.shown(project: project) == HelpItem.allCases)
        let tags = "utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github"
        #expect(HelpItem.help.url(project: nil)?.absoluteString == "https://github.com/manlybeachlabs/colima-desk?\(tags)")
        #expect(HelpItem.reportBug.url(project: nil)?.absoluteString == "https://github.com/manlybeachlabs/colima-desk/issues/new?labels=bug&\(tags)")
        #expect(HelpItem.allCases.map(\.title) == ["Colima Desk Help", "Colima Documentation", "Report a Bug", "Request a Feature", "Show Logs", "Copy Diagnostics"])
        #expect(HelpItem.colimaDocs.url(project: nil)?.absoluteString == "https://github.com/abiosoft/colima")
        #expect(HelpItem.reportBug.url(project: project)?.absoluteString == "https://example.com/desk/issues/new?labels=bug&\(tags)")
        #expect(HelpItem.requestFeature.url(project: project)?.absoluteString == "https://example.com/desk/issues/new?labels=enhancement&\(tags)")
        // The build's Info.plist key: empty or not a web address is no project.
        #expect(HelpLinks.project(info: [HelpLinks.infoKey: ""]) == nil)
        #expect(HelpLinks.project(info: [HelpLinks.infoKey: "file:///etc"]) == nil)
        #expect(HelpLinks.project(info: nil) == nil)
        #expect(HelpLinks.project(info: [HelpLinks.infoKey: " https://example.com/desk "]) == project)
        #expect(HelpCommands.commands.allSatisfy { $0.menu == .help && $0.key == nil })
        #expect(HelpCommands.item(forCommand: "shell-help-showLogs") == .showLogs)

        let opened = LockIsolated<[URL]>([])
        let revealed = LockIsolated<[String]>([])
        let store = makeStore(state()) {
            $0.hostClient.openURL = { url in opened.withValue { $0.append(url) } }
            $0.hostClient.revealInFinder = { path in revealed.withValue { $0.append(path) } }
            $0.diagnosticsClient.projectURL = { project }
            $0.diagnosticsClient.logFolder = { "/private/run/Library/Logs/Colima Desk" }
            $0.machinesClient.list = { [running, stopped] }
            $0.containersClient.list = { _ in [] }
            $0.kubeClient.pods = { _, _ in [] }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        #expect(store.state.helpProject == project)
        await store.send(.helpTapped(.reportBug))
        await store.send(.menuCommand(HelpItem.colimaDocs.commandID))
        await store.receive(\.helpTapped)
        await store.send(.helpTapped(.showLogs))
        await store.finish()
        #expect(opened.value.map(\.absoluteString) == ["https://example.com/desk/issues/new?labels=bug&\(tags)", "https://github.com/abiosoft/colima"])
        #expect(revealed.value == ["/private/run/Library/Logs/Colima Desk"])
    }

    @Test func CASE_SHELL_50_copyDiagnosticsHasVersionsAndNoPaths() async {
        let copied = LockIsolated<[String]>([])
        let docker = Machine(name: "default", status: .running, cpus: 2, memoryBytes: 4 << 30, dockerSocket: "/Users/name/.colima/default/docker.sock")
        let store = makeStore(state([docker, stopped])) {
            $0.hostClient.copy = { text in copied.withValue { $0.append(text) } }
            $0.diagnosticsClient.appVersion = { "0.2.0" }
            $0.diagnosticsClient.macOSVersion = { "26.1.0" }
            $0.machinesClient.version = { "0.10.3" }
            $0.machinesClient.engineInfo = { _ in EngineInfo(version: "28.3.2", apiVersion: "1.51", os: "Ubuntu", kernel: "6.8") }
            $0.continuousClock = ImmediateClock()
        }
        store.exhaustivity = .off
        await store.send(.helpTapped(.copyDiagnostics))
        await store.receive(\.diagnosticsReady)
        await store.finish()
        let text = copied.value.first ?? ""
        #expect(text.contains("Colima Desk 0.2.0\nmacOS 26.1.0\nColima 0.10.3\n"))
        #expect(text.contains("Machine default: running, vz, docker,"))
        #expect(text.contains("2 CPUs, 4 GB, Docker 28.3.2"))
        #expect(text.contains("Machine work: stopped"))
        #expect(!text.contains("/"))
        #expect(!text.contains(".colima"))
        #expect(store.state.toast == "Copied diagnostics: versions only, no file paths or names.")
    }

    @Test func CASE_SHELL_51_eachMachineIsItsOwnEngine() {
        #expect(ShellWords.ownThings == "Each machine has its own containers, images, volumes and networks.")
    }

    @Test func CASE_SHELL_52_finishedOperationsGoToTheLogOnce() async {
        let written = LockIsolated<[String]>([])
        let store = makeStore(state()) {
            $0.diagnosticsClient.appendLog = { text in written.withValue { $0.append(text) } }
            $0.machinesClient.list = { [running, stopped] }
            $0.containersClient.list = { _ in [] }
            $0.kubeClient.pods = { _, _ in [] }
        }
        store.exhaustivity = .off
        var op = DeskOperation(kind: .start, machine: "work", state: .running, started: Date(timeIntervalSince1970: 999_000))
        op.progress = ["starting colima", "provisioning docker"]
        await store.send(.operationsChanged([op]))
        #expect(written.value.isEmpty)
        op.state = .failed
        op.error = DeskError(.commandFailed, "error starting vm")
        await store.send(.operationsChanged([op]))
        await store.send(.operationsChanged([op]))
        await store.finish()
        #expect(written.value.count == 1)
        let entry = written.value.first ?? ""
        #expect(entry.contains(" start work: failed (error starting vm)\n  starting colima\n  provisioning docker\n"))
    }

    /// EV2-05, EV2-06, EV2-08 (spec shell-S51): every Docker page's engine-off state gets the Machines empty page's blocks from the shell: the
    /// caption with the time, the engine block (Use Apple Virtualization instead, Install Krunkit) and why Create is off; the tool list's
    /// "everything is back" reads the machines again.
    @Test func CASE_SHELL_55_engineOffBlocksLikeMachines() async {
        let listed = LockIsolated(0)
        let store = makeStore(state([], selected: nil)) { $0.machinesClient.list = { listed.withValue { $0 += 1 }; return [] } }
        store.exhaustivity = .off
        await store.send(.engine(.loaded(.krunkitMissing)))
        #expect(store.state.engine.blockedReason == "Install Krunkit or use Apple Virtualization to create the machine.")
        #expect(store.state.engine.caption(hostMemoryBytes: 16 << 30).hasSuffix("\nabout 300 MB to download, 1 to 5 minutes"))
        var model = EngineChoiceModel.engine(store.state.engine)
        #expect(model.blocked && model.showsUseVZ && model.words.useVZ == "Use Apple Virtualization instead" && model.words.installKrunkit == "Install Krunkit")
        await store.send(.engine(.useVZTapped))
        #expect(store.state.engine.blockedReason == nil && store.state.engine.vmType == .vz)
        model = EngineChoiceModel.engine(store.state.engine)
        #expect(!model.blocked && model.showsUseKrunkit)
        await store.send(.tools(.delegate(.ready))) { $0.load = .loading }
        await store.receive(\.machinesLoaded)
        #expect(listed.value >= 1)
    }

    /// Owner review 1 (T1): the page title sits 20 pt past the sidebar's edge as OrbStack's (168 + 20 = 188, measured on its pictures at
    /// 1280 x 800 and 1040 x 680), never against the edge; with the sidebar hidden, 12 after the toggle. Every page but Settings draws it.
    @Test func CASE_SHELL_56_toolbarTitleInLine() {
        #expect(PageToolbarMetrics.titleX(pageX: ShellWindow.sidebarWidth + 1) == 188)
        #expect(PageToolbarMetrics.titleX(pageX: 0) == PageToolbarMetrics.toggleEnd + 12)
        #expect(PageToolbarMetrics.titleX(pageX: ShellWindow.sidebarWidth + 1) - ShellWindow.sidebarWidth >= 16)
        #expect(SidebarItem.allCases.filter { !$0.ownsToolbar } == [.settings])
    }

    /// Owner's last notes (T1): the toggle's circle is the round buttons' 38 pt, 4 pt into its 44 pt item (AppKit puts the item at 92), so it
    /// starts 16 pt after the zoom button (which ends at 80) as OrbStack's; the item keeps its width, so the hidden-sidebar title does not move.
    @Test func CASE_SHELL_57_sidebarToggleRound() {
        #expect(PageToolbarMetrics.button == 38)
        #expect(92 + PageToolbarMetrics.toggleLead - 80 == 16)
        #expect(92 + PageToolbarMetrics.buttonSlot == PageToolbarMetrics.toggleEnd)
    }
}
