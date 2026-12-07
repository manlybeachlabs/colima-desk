import AppKit
import CastleDesign
import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMenuBar

private func machine(_ name: String, _ status: MachineStatus) -> Machine { Machine(name: name, status: status) }
/// A running container (a Compose member with `project`), with published host ports.
private func box(_ name: String, project: String? = nil, ports: [PortBinding] = [], state: ContainerState = .running) -> Container {
    Container(id: "id-\(name)", name: name, image: "nginx", state: state, status: "Up", created: Date(timeIntervalSince1970: 0), ports: ports, composeProject: project)
}
private let two = [machine("default", .running), machine("work", .stopped)]

private func makeStore(_ state: MenuBarFeature.State = .init(), _ setup: @Sendable (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MenuBarFeature> {
    TestStore(initialState: state) { MenuBarFeature() } withDependencies: {
        $0.navigator = NavigatorClient(open: { _ in }, requests: { .finished })
        $0.activationPolicy = ActivationPolicyClient(apply: { _ in })
        $0.continuousClock = TestClock()
        $0.operationsClient.updates = { .finished }
        $0.contextClient.dockerContexts = { [] }
        $0.containersClient.list = { _ in [] }
        $0.kubeClient.pods = { _, _ in [] }
        $0.updatesClient.checkForUpdates = {}
        $0.settingsClient.load = { DeskSettings() }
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

    /// Owner review 6 (T8): the status item draws the brand kit's llama (MenuBarTemplate.png, a template image), not the old container.
    @Test func CASE_MBR_29_iconIsTheBrandLlama() throws {
        let llama = try #require(BrandArt.menuBarTemplate, "the brand art bundle is missing")
        #expect(llama.isTemplate)
        #expect(llama.size == NSSize(width: 18, height: 18))
        #expect(llama.representations.contains { $0.pixelsWide == 36 })   // the @2x file is there
        #expect(StatusIcon.size == llama.size)
        // The running icon is the llama: its drawn pixels are the template's (same ink), the stopped one is fainter.
        func ink(_ image: NSImage) -> Double {
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 36, pixelsHigh: 36, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                                       isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            image.draw(in: NSRect(x: 0, y: 0, width: 36, height: 36))
            NSGraphicsContext.restoreGraphicsState()
            var sum = 0.0
            for x in 0..<36 { for y in 0..<36 { sum += Double(rep.colorAt(x: x, y: y)?.alphaComponent ?? 0) } }
            return sum
        }
        let template = ink(llama), running = ink(StatusIcon.image(for: .running)), stopped = ink(StatusIcon.image(for: .stopped))
        #expect(template > 50)
        #expect(abs(running - template) < template * 0.02)
        #expect(stopped < running * 0.6)
        #expect(StatusIcon.strength(.changing, frame: StatusIcon.firstFrame(for: .changing)) > StatusIcon.faint)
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
            $0.reading = ["default", "work"]      // a start reads the containers again
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.receive(\.containersLoaded)
        await store.receive(\.containersLoaded)
        #expect(store.state.reading.isEmpty && store.state.containers == ["default": [], "work": []])
    }

    @Test func CASE_MBR_07_stopMachine() async {
        let client = fakeMachines(two)
        var state = MenuBarFeature.State(phase: .loaded, machines: two)
        state.containers = ["default": []]          // no running container: no question
        let store = makeStore(state) { $0.machinesClient = client }
        await store.send(.itemTapped("default")) {
            $0.busy = ["default"]
            $0.machines[0].status = .stopping
            $0.containers = [:]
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
        await store.send(.onAppear) { $0.phase = .loading; $0.containersWanted = true }
        await store.receive(\.loaded) {
            $0.phase = .loaded
            $0.machines = two
            $0.containersWanted = false
            $0.reading = ["default"]                // the running machine's containers
        }
        await store.receive(\.containersLoaded) {
            $0.reading = []
            $0.containers = ["default": []]
        }
    }

    /// a-rev-4-03: every open of the menu reads again, and the rows stay on show while it loads.
    @Test func CASE_MBR_10_reloadsOnEveryOpen() async {
        let list = LockIsolated(two)
        let store = makeStore(MenuBarFeature.State(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { list.value } }
        list.setValue([machine("default", .stopped), machine("work", .stopped)])
        await store.send(.onAppear) { $0.containersWanted = true }     // loaded already: the rows stay, no "Looking for machines…"
        #expect(store.state.phase == .loaded && store.state.machines == two)
        await store.receive(\.loaded) { $0.machines = [machine("default", .stopped), machine("work", .stopped)]; $0.containersWanted = false }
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
        await store.receive(\.operationsChanged) {
            $0.operations = [op]
            $0.operationStates = [op.id: .running]
        }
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
        await store.send(.onAppear) { $0.phase = .loading; $0.containersWanted = true }
        await store.receive(\.loaded) { $0.phase = .loaded; $0.containersWanted = false }
        #expect(store.state.machines.isEmpty && store.state.iconState == .stopped)
    }

    @Test func CASE_MBR_12_notInstalled() async {
        let client = listOnly { throw DeskError.colimaNotInstalled }
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading; $0.containersWanted = true }
        await store.receive(\.loaded) { $0.phase = .failed(.colimaNotInstalled) }
        #expect(store.state.notInstalled && store.state.iconState == .stopped)
    }

    @Test func CASE_MBR_13_loadFailsAndRetries() async {
        let failing = LockIsolated(true)
        let client = listOnly { if failing.value { throw DeskError(.commandFailed, "colima list failed") }; return two }
        let store = makeStore { $0.machinesClient = client }
        await store.send(.onAppear) { $0.phase = .loading; $0.containersWanted = true }
        await store.receive(\.loaded) { $0.phase = .failed(DeskError(.commandFailed, "colima list failed")) }
        #expect(store.state.iconState == .error)
        failing.setValue(false)
        await store.send(.refreshTapped) { $0.phase = .loading }
        await store.receive(\.loaded) {
            $0.phase = .loaded
            $0.machines = two
            $0.containersWanted = false
            $0.reading = ["default"]
        }
        await store.receive(\.containersLoaded) { $0.reading = []; $0.containers = ["default": []] }
    }

    /// The sheet's menubar.not-installed and menubar.error surfaces drew the loading line: opening the menu on a failure keeps it shown
    /// while the machines are read again, and the answer replaces it.
    @Test func CASE_MBR_24_openingOnAFailureKeepsItShown() async {
        let client = listOnly { throw DeskError.colimaNotInstalled }
        let store = makeStore(.init(phase: .failed(.colimaNotInstalled))) { $0.machinesClient = client }
        await store.send(.onAppear) { $0.containersWanted = true }
        await store.receive(\.loaded)
        #expect(store.state.phase == .failed(.colimaNotInstalled))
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
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { two } }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitCancelled) { $0.quitQuestion = false }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(true)) { $0.stopOnQuit = true }
        var stops = fakeMachines(two)
        stops.list = { two }
        store.dependencies.machinesClient = stops
        await store.send(.quitConfirmed) { $0.quitStopping = true }
        await store.receive(\.quitStopFinished) { $0.quitStopping = false; $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(false)) { $0.stopOnQuit = false }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    @Test func CASE_MBR_18_quitSkipsQuestion() async {
        let stopped = [machine("a", .stopped)]
        let store = makeStore(.init(phase: .loaded, machines: stopped)) { $0.machinesClient = listOnly { stopped } }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided)
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    /// m3-rev-4-04: a machine that is starting or stopping asks too (quitting would cut it half way).
    @Test func CASE_MBR_20_quitAsksWhileAMachineChanges() async {
        let list = [machine("default", .stopped), machine("work", .starting)]
        let store = makeStore(.init(phase: .loaded, machines: list)) { $0.machinesClient = listOnly { list } }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        #expect(store.state.changingNames == ["work"])
    }

    /// m3-rev-4-05: Quit reads the machines first; one stopped (or started) outside the app decides the question.
    @Test func CASE_MBR_21_quitReadsTheMachinesFirst() async {
        let stale = MenuBarFeature.State(phase: .loaded, machines: two)
        let outsideStop = makeStore(stale) { $0.machinesClient = listOnly { [machine("default", .stopped), machine("work", .stopped)] } }
        await outsideStop.send(.quitTapped)
        await outsideStop.receive(\.quitDecided) { $0.machines = [machine("default", .stopped), machine("work", .stopped)] }
        await outsideStop.receive(.delegate(.terminate(stopMachines: false)))
        let idle = MenuBarFeature.State(phase: .loaded, machines: [machine("a", .stopped)])
        let outsideStart = makeStore(idle) { $0.machinesClient = listOnly { [machine("a", .running)] } }
        await outsideStart.send(.quitTapped)
        await outsideStart.receive(\.quitDecided) { $0.machines = [machine("a", .running)]; $0.quitQuestion = true }
    }

    /// m3-rev-4-05: the menu reads the machines on a timer, so the icon follows a change made outside the app.
    @Test func CASE_MBR_22_pollsTheMachines() async {
        let clock = TestClock()
        let list = LockIsolated(two)
        let store = makeStore(.init(phase: .loaded, machines: two)) {
            $0.continuousClock = clock
            $0.machinesClient = listOnly { list.value }
        }
        await store.send(.startListening)
        list.setValue([machine("default", .stopped), machine("work", .stopped)])
        await clock.advance(by: MenuBarFeature.pollInterval)
        await store.receive(\.pollTick)
        await store.receive(\.loaded) { $0.machines = [machine("default", .stopped), machine("work", .stopped)] }
        #expect(store.state.iconState == .stopped)
        await store.send(.quitCancelled)
        await store.skipInFlightEffects()
    }

    // MARK: menubar-S36 Quit remembers the answer

    /// "Don't ask again" with "Also stop the machines": Quit saves Stop the machines (read, change, save: the other settings stay), then stops and quits.
    @Test func CASE_MBR_44_rememberWithStopSavesStop() async {
        let saved = SavedSettings(DeskSettings(launchAtLogin: true, refreshSeconds: 9))
        let store = makeStore(.init(phase: .loaded, machines: two)) {
            var stops = fakeMachines(two)
            stops.list = { two }
            $0.machinesClient = stops
            saved.install(into: &$0)
        }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(true)) { $0.stopOnQuit = true }
        await store.send(.quitRememberToggled(true)) { $0.rememberQuit = true }
        await store.send(.quitConfirmed) { $0.quitStopping = true }
        await store.receive(\.quitStopFinished) { $0.quitStopping = false; $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
        #expect(saved.value == DeskSettings(launchAtLogin: true, refreshSeconds: 9, quitWithMachinesRunning: .stop))
    }

    /// "Don't ask again" with "Also stop the machines" clear: Quit saves Keep them running and quits once it is saved.
    @Test func CASE_MBR_45_rememberWithoutStopSavesKeepRunning() async {
        let saved = SavedSettings(DeskSettings())
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { two }; saved.install(into: &$0) }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitRememberToggled(true)) { $0.rememberQuit = true }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
        #expect(saved.value.quitWithMachinesRunning == .keepRunning)
        #expect(saved.saves == 1)
    }

    /// Cancel saves nothing and clears both boxes; a Quit without the box saves nothing either.
    @Test func CASE_MBR_46_cancelSavesNothing() async {
        let saved = SavedSettings(DeskSettings())
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { two }; saved.install(into: &$0) }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitStopToggled(true)) { $0.stopOnQuit = true }
        await store.send(.quitRememberToggled(true)) { $0.rememberQuit = true }
        await store.send(.quitCancelled) { $0.quitQuestion = false; $0.stopOnQuit = false; $0.rememberQuit = false }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
        #expect(saved.saves == 0)
        #expect(saved.value.quitWithMachinesRunning == .ask)
    }

    /// Saved Keep them running: Quit ends the app at once, no question, no stop.
    @Test func CASE_MBR_47_keepRunningQuitsAtOnce() async {
        let saved = SavedSettings(DeskSettings(quitWithMachinesRunning: .keepRunning))
        let store = makeStore(.init(phase: .loaded, machines: two)) { $0.machinesClient = listOnly { two }; saved.install(into: &$0) }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided)
        await store.receive(.delegate(.terminate(stopMachines: false)))
        #expect(!store.state.quitQuestion && saved.saves == 0)
    }

    /// Saved Stop the machines: the question opens in its stopping state ("Stopping default…") and the app quits once they stop.
    @Test func CASE_MBR_48_stopGoesToStoppingThenQuits() async {
        let stopped = LockIsolated<[String]>([])
        let saved = SavedSettings(DeskSettings(quitWithMachinesRunning: .stop))
        let store = makeStore(.init(phase: .loaded, machines: two)) {
            var client = MachinesClient()
            client.list = { two }
            client.stop = { name in stopped.withValue { $0.append(name) } }
            $0.machinesClient = client
            saved.install(into: &$0)
        }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true; $0.stopOnQuit = true; $0.quitStopping = true }
        await store.receive(\.quitStopFinished) { $0.quitStopping = false; $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
        #expect(stopped.value == ["default"])
        #expect(saved.saves == 0)
    }

    /// Saved Stop the machines and the stop fails: the question shows the sentence with Quit Anyway and Cancel, the app does not quit by itself.
    @Test func CASE_MBR_49_savedStopFailureShowsQuitAnyway() async {
        let saved = SavedSettings(DeskSettings(quitWithMachinesRunning: .stop))
        let store = makeStore(.init(phase: .loaded, machines: two)) {
            var client = MachinesClient()
            client.list = { two }
            client.stop = { _ in throw DeskError(.commandFailed, "disk is busy") }
            $0.machinesClient = client
            saved.install(into: &$0)
        }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true; $0.stopOnQuit = true; $0.quitStopping = true }
        await store.receive(\.quitStopFinished) { $0.quitStopping = false; $0.quitError = "Could not stop default: disk is busy" }
        await store.send(.quitAnywayTapped) { $0.quitQuestion = false; $0.quitError = nil }
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    /// A machine starting or stopping asks whatever the saved choice (quitting could leave it half done).
    @Test func CASE_MBR_50_changingMachineAsksDespiteTheChoice() async {
        let list = [machine("default", .running), machine("work", .starting)]
        for choice in [DeskSettings.QuitMachines.keepRunning, .stop] {
            let saved = SavedSettings(DeskSettings(quitWithMachinesRunning: choice))
            let store = makeStore(.init(phase: .loaded, machines: list)) { $0.machinesClient = listOnly { list }; saved.install(into: &$0) }
            await store.send(.quitTapped)
            await store.receive(\.quitDecided) { $0.quitQuestion = true }
            #expect(!store.state.quitStopping)
        }
    }

    /// Settings that cannot be read ask, as Ask every time.
    @Test func CASE_MBR_51_failedSettingsReadAsks() async {
        let store = makeStore(.init(phase: .loaded, machines: two)) {
            $0.machinesClient = listOnly { two }
            $0.settingsClient.load = { throw DeskError(.permissionDenied, "The settings file could not be read") }
        }
        await store.send(.quitTapped)
        await store.receive(\.quitDecided) { $0.quitQuestion = true }
        // "Don't ask again" with settings that cannot be read leaves them alone (no defaults written over the person's choices).
        await store.send(.quitRememberToggled(true)) { $0.rememberQuit = true }
        await store.send(.quitConfirmed) { $0.quitQuestion = false }
        await store.receive(.delegate(.terminate(stopMachines: false)))
    }

    /// The dialog's words and its two render surfaces (both boxes; the saved Stop's stopping state).
    @Test func CASE_MBR_52_rememberBoxWordsAndSurfaces() {
        #expect(MenuBarQuitQuestion.rememberNote == "You can change this in Settings > General.")
        let ids = Set(MenuBarSurfaces.surfaces.map(\.id))
        #expect(ids.isSuperset(of: ["menubar.quit-question", "menubar.quit-question-remember", "menubar.quit-question-saved-stop"]))
    }

    /// m3-rev-4-03: a stop that never ends is cut at the limit and says so.
    @Test func CASE_MBR_23_quitStopTimesOut() async {
        let clock = TestClock()
        var hanging = MachinesClient()
        hanging.list = { two }
        hanging.stop = { _ in try await Task.sleep(for: .seconds(3600)) }
        let client = hanging
        let store = makeStore(.init(phase: .loaded, machines: two, quitQuestion: true)) {
            $0.continuousClock = clock
            $0.machinesClient = client
        }
        await store.send(.quitStopToggled(true)) { $0.stopOnQuit = true }
        await store.send(.quitConfirmed) { $0.quitStopping = true }
        await clock.advance(by: MenuBarFeature.quitStopLimit)
        await store.receive(\.quitStopFinished) { $0.quitStopping = false; $0.quitError = "Stopping took longer than a minute" }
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

    // MARK: machine-ux A2: header, where docker commands go, a create, the first machine

    /// M40: the header says "Colima not installed" when it is missing, never "Colima stopped".
    @Test func CASE_MBR_25_headerWords() {
        #expect(MenuBarFeature.State(phase: .failed(.colimaNotInstalled)).header == "Colima not installed")
        // T9 (coordinator review 4): the header names the machine and counts its running containers once they are known.
        #expect(MenuBarFeature.State(phase: .loaded, machines: two).header == "default running")
        var state = MenuBarFeature.State(phase: .loaded, machines: two)
        state.containers = ["default": [box("web"), box("db"), box("api"), box("k8s_pod_x")]]
        #expect(state.header == "default running · 3 containers")
        state.machines[1].status = .running
        #expect(state.header == "2 machines running")
        state.containers["work"] = [box("one")]
        #expect(state.header == "2 machines running · 4 containers")
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .stopped)]).header == "No machine running")
        #expect(MenuBarFeature.State(phase: .loaded, machines: [machine("a", .starting)]).header == "a starting…")
        #expect(MenuBarFeature.State(phase: .loaded).header == "No machines yet")
    }

    /// M20: a create shows "work · Creating… 1:12" and turns the icon to changing; the operations come from the backend.
    @Test func CASE_MBR_26_createShows() async {
        let t = Date(timeIntervalSince1970: 0)
        let create = DeskOperation(kind: .create, machine: "work", state: .running, started: t)
        let store = makeStore(.init(phase: .loaded, machines: [machine("default", .running)])) {
            $0.machinesClient = listOnly { [machine("default", .running)] }
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.operationsChanged([create])) { $0.operations = [create] }
        #expect(store.state.runningCreate == create)
        #expect(store.state.iconState == .changing)
        #expect(creatingTitle(create, now: t.addingTimeInterval(72)) == "work · Creating… 1:12")
        await store.receive(\.loaded)
    }

    /// M27, T7, T8, T9: each running machine's submenu offers "Use for docker commands" (the chosen one checked, ">_" in its title); no
    /// other app is ever listed (there is no Context submenu). Choosing work asks the shell to switch (it stores the choice): the menu
    /// never writes the docker target or the choice itself. A stopped chosen machine says docker commands wait for it.
    @Test func CASE_MBR_27_useForDockerCommands() async {
        let both = [machine("default", .running), machine("work", .running), machine("old", .stopped)]
        var state = MenuBarFeature.State(phase: .loaded, machines: both)
        state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
        state.$dockerChoice.withLock { $0 = "colima" }
        #expect(state.isDockerTarget("default") && !state.isDockerTarget("work"))
        #expect(state.machineTitle(both[0]) == ">_ default · Running" && state.machineTitle(both[1]) == "work · Running")
        #expect(state.machineItems(both[1]) == [.stop, .restart, .useForDocker, .open])
        #expect(state.machineItems(both[2]) == [.start, .open])      // a stopped machine cannot take docker commands
        #expect(state.dockerWaiting(both[0]) == nil)
        // docker pointing at another app: no machine marked, nothing named.
        state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "desktop-linux") }
        state.$dockerChoice.withLock { $0 = nil }
        #expect(!both.contains { state.isDockerTarget($0.name) })
        #expect(!both.map { state.machineTitle($0) }.contains { $0.contains(">_") })
        // The chosen machine is stopped: its submenu says docker commands wait for it (Start is there).
        state.$dockerChoice.withLock { $0 = "colima-old" }
        #expect(state.dockerWaiting(both[2]) == "old is stopped. docker commands wait for it.")
        #expect(state.machineTitle(both[2]) == ">_ old · Stopped")
        state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
        state.$dockerChoice.withLock { $0 = "colima" }
        let store = makeStore(state)
        await store.send(.useForDockerTapped("default"))       // docker commands go there already: nothing
        await store.send(.useForDockerTapped("work"))
        await store.receive(.delegate(.useForDocker("work")))
        #expect(store.state.dockerChoice == "colima" && store.state.dockerTarget == DockerTarget(contextName: "colima"))   // untouched by the menu
    }

    /// M03: with no machine the menu offers Create Default Machine…: the recommended machine, activated (D-037), and the window opens.
    @Test func CASE_MBR_28_createDefaultMachine() async {
        let created = LockIsolated([MachineConfig]())
        let store = makeStore(.init(phase: .loaded)) {
            var client = MachinesClient()
            client.list = { [] }
            client.create = { config in created.withValue { $0.append(config) } }
            $0.machinesClient = client
            $0.hostClient.memoryBytes = { 16 << 30 }
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.createDefaultTapped)
        await store.receive(.delegate(.openWindow))
        await store.receive(\.createDefaultFinished)
        await store.receive(\.loaded)
        #expect(created.value.count == 1)
        #expect(created.value.first?.name == "default" && created.value.first?.activate == true && created.value.first?.memoryGiB == 4)
    }
}

/// The settings a quit reads and saves (a fake SettingsClient that keeps them and counts the saves).
private final class SavedSettings: @unchecked Sendable {
    private let box: LockIsolated<(DeskSettings, Int)>
    init(_ settings: DeskSettings) { box = LockIsolated((settings, 0)) }
    var value: DeskSettings { box.value.0 }
    var saves: Int { box.value.1 }
    func install(into values: inout DependencyValues) {
        let box = box
        values.settingsClient.load = { box.value.0 }
        values.settingsClient.save = { settings in box.withValue { $0 = (settings, $0.1 + 1) } }
    }
}
