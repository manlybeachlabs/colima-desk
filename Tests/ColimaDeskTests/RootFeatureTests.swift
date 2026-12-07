import ComposableArchitecture
import DeskFakes
import DeskKit
import FeatureContainers
import FeatureFirstRun
import FeatureMachines
import FeatureMenuBar
import FeatureSettings
import FeatureImages
import FeatureNetworks
import FeatureShell
import FeatureVolumes
import Foundation
import Testing
@testable import ColimaDesk

// Case ids: docs/test-cases-root.md.

private func machine(_ name: String, _ status: MachineStatus) -> Machine { Machine(name: name, status: status) }

@MainActor
private func makeStore(_ state: RootFeature.State = RootFeature.State(), _ setup: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<RootFeature> {
    let store = TestStore(initialState: state) { RootFeature() } withDependencies: {
        $0.navigator = Navigator().client
        $0.activationPolicy = ActivationPolicyClient(apply: { _ in })
        $0.operationsClient.updates = { .finished }
        $0.continuousClock = TestClock()
        $0.contextClient.dockerContexts = { [] }
        $0.settingsClient.load = { DeskSettings() }
        setup(&$0)
    }
    store.exhaustivity = .off
    return store
}

@MainActor
@Suite struct RootFeatureTests {
    /// a-rev-4-01: first run's requests reach the root, which listens from launch. First run's Customize… opens the Machines page with the sheet
    /// named default (D-037). (A1 sends this request from `FirstRunFeature.customizeTapped`; the test sends the same request through the navigator.)
    @Test func CASE_ROOT_01_firstRunCreateOpensSheet() async {
        // m3-rev-4-11: the root's own `.onAppear` starts the listeners (not the test), so the guard fails if the root stops doing it.
        let store = makeStore(RootFeature.State(firstRunMode: .show)) {
            $0.settingsClient.load = { DeskSettings() }
            $0.settingsClient.launchAtLogin = { false }
            $0.machinesClient.list = { [] }
        }
        #expect(store.state.showsFirstRun)
        let listening = await store.send(.onAppear)
        try? await Task.sleep(for: .milliseconds(200))
        store.dependencies.navigator.open(NavigationRequest(page: .machines, selection: "new?name=default"))
        await store.receive(\.shell.navigated, timeout: .seconds(5))
        await store.receive(\.machines.newMachinePrefilled, timeout: .seconds(5))
        #expect(!store.state.showsFirstRun)
        #expect(store.state.shell.selection == .machines)
        #expect(store.state.machines.sheet?.config.name == "default")
        #expect(store.state.machines.sheet?.config.activate == true)      // no machine yet: the first one becomes docker's target
        await listening.cancel()
    }

    /// machine-ux A0: the selection query of a route ("new?name=work").
    @Test func CASE_ROOT_40_routeQuery() {
        #expect(RootFeature.query("new?name=work", path: "new", key: "name") == "work")
        #expect(RootFeature.query("new?name=my%20box", path: "new", key: "name") == "my box")
        #expect(RootFeature.query("new", path: "new", key: "name") == nil)
        #expect(RootFeature.query("edit/work", path: "new", key: "name") == nil)
    }

    /// D-041 (T15): the app menu's About Colima Desk opens the main window, in front, on the About page (not the standard panel); the
    /// sidebar row shows the page in the main window (it is not its own window, unlike Settings).
    @Test func CASE_ROOT_47_aboutMenuOpensThePage() async {
        let store = makeStore(RootFeature.State())
        await store.send(.shell(.sidebarSelected(.machines)))
        await store.send(.aboutMenuTapped)
        #expect(store.state.shell.selection == .about)
        #expect(store.state.openWindowRequests == 1)
        #expect(store.state.settingsWindowRequests == 0)
        await store.send(.shell(.sidebarSelected(.containers)))
        await store.send(.shell(.sidebarSelected(.about)))
        #expect(store.state.shell.selection == .about && store.state.settingsWindowRequests == 0)
    }

    /// a-rev-4-01: the menu bar's Settings… while first run shows. D-033: Settings is its own window, the main window keeps its page.
    @Test func CASE_ROOT_02_settingsRequestDuringFirstRun() async {
        let store = makeStore(RootFeature.State(firstRunMode: .show))
        await store.send(.shell(.sidebarSelected(.machines)))
        await store.send(.shell(.navigated(NavigationRequest(page: .settings))))
        #expect(!store.state.showsFirstRun)
        #expect(store.state.settingsWindowRequests == 1)
        #expect(store.state.shell.selection == .machines)
        // The sidebar row and Command comma open the window too.
        await store.send(.shell(.sidebarSelected(.settings)))
        #expect(store.state.settingsWindowRequests == 2)
        #expect(store.state.shell.selection == .machines)
    }

    /// a-rev-4-02: the quit question is drawn by the root over the window, so the window is brought forward.
    @Test func CASE_ROOT_03_quitAsksInTheWindow() async {
        var state = RootFeature.State()
        state.menuBar = MenuBarFeature.State(phase: .loaded, machines: [machine("default", .running)])
        let store = makeStore(state) { $0.machinesClient.list = { [machine("default", .running)] } }
        await store.send(.menuBar(.quitTapped))
        await store.receive(\.menuBar.quitDecided)
        #expect(store.state.menuBar.quitQuestion)
        #expect(store.state.openWindowRequests == 1)
        #expect(!store.state.terminateRequested)
        await store.send(.menuBar(.quitCancelled))
        #expect(!store.state.menuBar.quitQuestion && !store.state.terminateRequested)
        // nothing running: no question, the app ends
        var idle = RootFeature.State()
        idle.menuBar = MenuBarFeature.State(phase: .loaded, machines: [machine("default", .stopped)])
        let quiet = makeStore(idle) { $0.machinesClient.list = { [machine("default", .stopped)] } }
        await quiet.send(.menuBar(.quitTapped))
        await quiet.receive(\.menuBar.quitDecided)
        await quiet.receive(\.readyToTerminate, timeout: .seconds(5))
        #expect(quiet.state.terminateRequested && quiet.state.openWindowRequests == 0)
    }

    @Test func CASE_ROOT_04_quitStopsMachinesFirst() async {
        let stopped = LockIsolated<[String]>([])
        var state = RootFeature.State()
        state.menuBar = MenuBarFeature.State(phase: .loaded, machines: [machine("default", .running), machine("work", .stopped)])
        let store = makeStore(state) {
            var client = MachinesClient()
            client.list = { [machine("default", .running), machine("work", .stopped)] }
            client.stop = { name in stopped.withValue { $0.append(name) } }
            $0.machinesClient = client
        }
        await store.send(.menuBar(.quitTapped))
        await store.receive(\.menuBar.quitDecided)
        await store.send(.menuBar(.quitStopToggled(true)))
        await store.send(.menuBar(.quitConfirmed))
        await store.receive(\.readyToTerminate, timeout: .seconds(5))
        #expect(stopped.value == ["default"])
        #expect(store.state.terminateRequested)
    }

    /// menubar-S36: a saved Stop the machines brings the window forward with the question stopping, then quits; Keep them running quits at once.
    @Test func CASE_ROOT_50_savedQuitChoice() async {
        let stopped = LockIsolated<[String]>([])
        var state = RootFeature.State()
        state.menuBar = MenuBarFeature.State(phase: .loaded, machines: [machine("default", .running)])
        let store = makeStore(state) {
            var client = MachinesClient()
            client.list = { [machine("default", .running)] }
            client.stop = { name in stopped.withValue { $0.append(name) } }
            $0.machinesClient = client
            $0.settingsClient.load = { DeskSettings(quitWithMachinesRunning: .stop) }
        }
        await store.send(.menuBar(.quitTapped))
        await store.receive(\.menuBar.quitDecided)
        #expect(store.state.openWindowRequests == 1)
        await store.receive(\.readyToTerminate, timeout: .seconds(5))
        #expect(stopped.value == ["default"] && store.state.terminateRequested)
        let keep = makeStore(state) {
            $0.machinesClient.list = { [machine("default", .running)] }
            $0.settingsClient.load = { DeskSettings(quitWithMachinesRunning: .keepRunning) }
        }
        await keep.send(.menuBar(.quitTapped))
        await keep.receive(\.menuBar.quitDecided)
        await keep.receive(\.readyToTerminate, timeout: .seconds(5))
        #expect(keep.state.terminateRequested && keep.state.openWindowRequests == 0 && !keep.state.menuBar.quitQuestion)
    }

    /// m3-rev-4-03: a stop that fails does not quit; the question stays open with the sentence.
    @Test func CASE_ROOT_21_quitStaysWhenAStopFails() async {
        var state = RootFeature.State()
        state.menuBar = MenuBarFeature.State(phase: .loaded, machines: [machine("default", .running)])
        let store = makeStore(state) {
            var client = MachinesClient()
            client.list = { [machine("default", .running)] }
            client.stop = { _ in throw DeskError(.commandFailed, "cannot stop: disk is busy") }
            $0.machinesClient = client
        }
        await store.send(.menuBar(.quitTapped))
        await store.receive(\.menuBar.quitDecided)
        await store.send(.menuBar(.quitStopToggled(true)))
        await store.send(.menuBar(.quitConfirmed))
        await store.receive(\.menuBar.quitStopFinished, timeout: .seconds(5))
        #expect(!store.state.terminateRequested)
        #expect(store.state.menuBar.quitQuestion)
        #expect(store.state.menuBar.quitError == "Could not stop default: cannot stop: disk is busy")
        await store.send(.menuBar(.quitAnywayTapped))
        await store.receive(\.readyToTerminate, timeout: .seconds(5))
        #expect(store.state.terminateRequested)
    }

    @Test func CASE_ROOT_05_windowCountDockPolicy() async {
        let applied = LockIsolated<[DockPolicy]>([])
        let store = makeStore { $0.activationPolicy = ActivationPolicyClient(apply: { policy in applied.withValue { $0.append(policy) } }) }
        await store.send(.windowAppeared)
        await store.receive(\.menuBar.windowCountChanged)
        await store.send(.windowDisappeared)
        await store.receive(\.menuBar.windowCountChanged)
        await store.send(.windowDisappeared)      // never below zero
        #expect(store.state.windowCount == 0)
        await store.finish()
        #expect(applied.value.first == .regular && applied.value.last == .accessory)
    }

    /// a-rev-4-04 and 05: the saved choices reach the shell.
    @Test func CASE_ROOT_06_settingsReachShell() async {
        let saved = DeskSettings(defaultMachine: "work", refreshSeconds: 10)
        let world = World(scenario: .busy20, delay: .zero)
        let store = makeStore {
            world.clients.install(into: &$0)
            $0.settingsClient.load = { saved }
            $0.continuousClock = TestClock()
        }
        await store.send(.onAppear)
        await store.receive(\.settingsLoaded, timeout: .seconds(5))
        await store.receive(\.shell.settingsApplied, timeout: .seconds(5))
        #expect(store.state.shell.defaultMachine == "work" && store.state.shell.refreshSeconds == 10)
        await store.send(.shell(.settingsApplied(defaultMachine: nil, refreshSeconds: 0)))      // stops the timer before the test ends
        await store.finish()
    }

    /// The Settings window is its own window (D-033): its key state, not the shell's page, turns the pane commands on.
    @Test @MainActor func CASE_SET_21_settingsWindowKeyStateIsKept() async {
        let store = TestStore(initialState: RootFeature.State()) { RootFeature() }
        await store.send(.settingsWindowKeyChanged(true)) { $0.settingsWindowIsKey = true }
        await store.send(.settingsWindowKeyChanged(false)) { $0.settingsWindowIsKey = false }
    }

    /// a-rev-4-08: Command-Option-1 to 4 reach the Settings page, and only while it shows.
    @Test func CASE_SET_16_rootDispatchesPaneShortcuts() {
        let state = RootFeature.State()
        guard case .settings(.selectPane(.docker))? = RootCommands.dispatch("settings.pane.docker", state: state) else {
            Issue.record("settings.pane.docker did not dispatch selectPane(.docker)"); return
        }
        #expect(RootCommands.isActive("settings.pane.docker", on: .settings))
        #expect(!RootCommands.isActive("settings.pane.docker", on: .containers))
        let keyed = RootCommands.keyed(on: .settings)
        #expect(SettingsCommands.commands.allSatisfy { keyed.contains($0.id) })
        #expect(RootCommands.keyed(on: .containers).isDisjoint(with: SettingsCommands.commands.map(\.id)))
    }

    /// m3-rev-3-13 and 09: every menu item of the three resource pages reaches that page's own `menuCommand`, so a new command id cannot pass the
    /// page's tests and still do nothing in the menu; Volumes has Refresh like the other two.
    @Test func CASE_ROOT_31_everyResourceMenuItemDispatchesToItsPage() {
        var state = RootFeature.State()
        state.images.selection = "sha256:x"
        state.volumes.selection = "v"
        state.networks.selection = "n"
        let images = Set(ImagesCommands.commands.map(\.id)), volumes = Set(VolumesCommands.commands.map(\.id)), networks = Set(NetworksCommands.commands.map(\.id))
        for id in images {
            guard case .images(.menuCommand(id))? = RootCommands.dispatch(id, state: state) else { Issue.record("\(id) does not reach the Images page"); continue }
        }
        for id in volumes {
            guard case .volumes(.menuCommand(id))? = RootCommands.dispatch(id, state: state) else { Issue.record("\(id) does not reach the Volumes page"); continue }
        }
        for id in networks {
            guard case .networks(.menuCommand(id))? = RootCommands.dispatch(id, state: state) else { Issue.record("\(id) does not reach the Networks page"); continue }
        }
        #expect(volumes.contains(VolumesCommands.refresh))
        #expect(RootCommands.menuItems.contains { $0.id == VolumesCommands.refresh && $0.key == "r" })
    }

    /// L-25: the live backend is told when the main window starts or stops being seen (shown, closed, hidden, in the Dock).
    @Test func CASE_ROOT_08_windowVisibilityDrivesLiveViewer() async {
        let calls = LockIsolated<[String]>([])
        let store = makeStore { $0.liveViewer = LiveViewerClient(begin: { calls.withValue { $0.append("begin") } }, end: { calls.withValue { $0.append("end") } }) }
        await store.send(.windowAppeared)
        await store.send(.windowVisibilityChanged(false)) { $0.windowHidden = true }
        await store.send(.windowVisibilityChanged(false))
        await store.send(.windowVisibilityChanged(true)) { $0.windowHidden = false }
        await store.send(.windowDisappeared)
        // Hidden while no window is open: nothing to tell; showing the app again without a window: still nobody looks.
        await store.send(.windowVisibilityChanged(false))
        await store.send(.windowVisibilityChanged(true))
        await store.send(.windowAppeared)
        await store.skipReceivedActions(strict: false)
        await store.finish()
        #expect(calls.value == ["begin", "end", "begin", "end", "begin"])
    }

    /// Containers 12: the Logs, Files and Stats items are on only while their tab of the container detail shows.
    @Test func CASE_ROOT_09_containersTabItemsFollowTheTab() {
        #expect(RootCommands.isEnabled("logs-clear", on: .containers, containersTab: .logs))
        #expect(!RootCommands.isEnabled("logs-clear", on: .containers, containersTab: .files))
        #expect(!RootCommands.isEnabled("logs-clear", on: .containers, containersTab: nil))
        #expect(RootCommands.isEnabled("containers-files-up", on: .containers, containersTab: .files))
        #expect(!RootCommands.isEnabled("containers-files-up", on: .containers, containersTab: .stats))
        #expect(RootCommands.isEnabled("containers-stats-pause", on: .containers, containersTab: .stats))
        #expect(!RootCommands.isEnabled("containers-stats-pause", on: .images, containersTab: .stats))
        // Commands of the whole page stay on whatever the tab.
        #expect(RootCommands.isEnabled(ContainersCommands.refresh, on: .containers, containersTab: .logs))
    }

    // MARK: machine-ux A2: launch flags and start on open

    /// M55, T12: `--start-default on|off`, `--appearance light|dark|system`, `--window-size WxH`; without the start flag a person's run
    /// follows the saved setting (nil) and a fake or private run never starts a machine (off).
    @Test func CASE_ROOT_43_launchFlags() {
        let release = "cx.castle.colima-desk.app"
        var options = LaunchOptions.parse(["--start-default", "off", "--appearance", "dark", "--window-size", "1040x680"], bundleIdentifier: release)
        #expect(options.startDefault == false && options.appearance == .dark && options.windowSize == CGSize(width: 1040, height: 680))
        #expect(options.startDefaultRule(privateRun: false) == false)
        options = LaunchOptions.parse(["--start-default", "on", "--backend", "fake"], bundleIdentifier: release)
        #expect(options.startDefaultRule(privateRun: true) == true)
        options = LaunchOptions.parse([], bundleIdentifier: release)
        #expect(options.startDefault == nil && options.appearance == nil && options.windowSize == nil)
        #expect(options.startDefaultRule(privateRun: false) == nil)     // the saved setting decides
        #expect(options.startDefaultRule(privateRun: true) == false)
        #expect(LaunchOptions.parse(["--backend", "fake"], bundleIdentifier: release).startDefaultRule(privateRun: false) == false)
        options = LaunchOptions.parse(["--start-default", "maybe", "--appearance", "pink", "--window-size", "10x10"], bundleIdentifier: release)
        #expect(options.startDefault == nil && options.appearance == nil && options.windowSize == nil)
        #expect(LaunchOptions.size("1280X800") == CGSize(width: 1280, height: 800))
    }

    /// T12: once the settings are read the root tells the shell whether to start the opening machine: the setting (on by default), the
    /// launch flag over it, and never while first run shows.
    @Test func CASE_ROOT_44_startOnOpenDecision() async {
        #expect(RootFeature.State().shell.openStart == .waitingForSettings)
        var state = RootFeature.State(firstRunMode: .skip)
        state.appSettings = DeskSettings(firstRunDone: true)
        #expect(state.startsDefaultOnOpen)                         // the saved default: on
        state.appSettings?.startDefaultMachineOnOpen = false
        #expect(!state.startsDefaultOnOpen)
        state.startDefaultRule = true
        #expect(state.startsDefaultOnOpen)                         // the flag wins
        var firstRun = RootFeature.State(firstRunMode: .show, startDefaultRule: true)
        firstRun.appSettings = DeskSettings()
        #expect(!firstRun.startsDefaultOnOpen)                     // first run has its own steps
        let store = makeStore(RootFeature.State(firstRunMode: .skip, startDefaultRule: false)) {
            $0.settingsClient.load = { DeskSettings(firstRunDone: true) }
            $0.settingsClient.launchAtLogin = { false }
            $0.machinesClient.list = { [] }
            $0.contextClient.dockerContexts = { [] }
        }
        await store.send(.settingsLoaded(DeskSettings(firstRunDone: true)))
        await store.receive(\.shell.startOnOpenDecided, timeout: .seconds(5))
        #expect(store.state.shell.openStart == .done)
        await store.finish()
    }
}

extension RootFeatureTests {
    /// ux A4 (M17): an image's Run… asks for `new?image=<ref>` on Containers: the New Container sheet opens with that image; `new` opens it empty.
    @Test func CASE_ROOT_41_containersNewRoute() async {
        let store = makeStore()
        store.exhaustivity = .off
        store.state.containers.$machine.withLock { $0 = "default" }
        await store.send(.shell(.navigated(NavigationRequest(page: .containers, selection: "new?image=alpine%3Alatest"))))
        await store.receive(\.containers.newContainerTapped)
        #expect(store.state.containers.newContainer?.image == "alpine:latest")
        await store.send(.containers(.newContainer(.dismiss)))
        await store.send(.shell(.navigated(NavigationRequest(page: .containers, selection: "new"))))
        await store.receive(\.containers.newContainerTapped)
        #expect(store.state.containers.newContainer?.image == "")
        await store.skipInFlightEffects()
    }

    /// Parity C11: Open in New Window opens the selected container, image, volume or machine in its own window; off with nothing selected,
    /// and the toolbar button follows; ⌘I is no page command's key.
    @Test func CASE_ROOT_45_openInNewWindow() async {
        let web = Container(id: "c1", name: "web", image: "nginx", state: .running, status: "Up", created: Date(timeIntervalSince1970: 0))
        var state = RootFeature.State()
        state.shell.$selectedMachine.withLock { $0 = "default" }
        state.containers.containers = [web]
        let store = makeStore(state) {
            $0.containersClient.inspect = { _, _ in throw DeskError(.commandFailed, "not in this test") }
            $0.machinesClient.details = { _ in throw DeskError(.commandFailed, "not in this test") }
        }
        #expect(ItemWindows.ref(store.state) == nil)
        await store.send(.openInNewWindow)
        #expect(store.state.itemWindowRequests == 0)
        // A container selected: the request names it, its machine and its name; the toolbar button turns on.
        await store.send(.containers(.selected(.container("c1"))))
        #expect(store.state.shell.canOpenInNewWindow)
        await store.send(.shell(.openInNewWindowTapped))
        #expect(store.state.itemWindowRequest == ItemWindowRef(kind: .container, id: "c1", machine: "default", title: "web"))
        #expect(store.state.itemWindowRequests == 1)
        await store.send(.openInNewWindow)
        #expect(store.state.itemWindowRequests == 2)
        // A project row is no item window.
        await store.send(.containers(.selected(.group("shop"))))
        #expect(ItemWindows.ref(store.state) == nil)
        // A machine on Machines.
        await store.send(.shell(.sidebarSelected(.machines)))
        await store.send(.machines(.select("work")))
        #expect(ItemWindows.ref(store.state) == ItemWindowRef(kind: .machine, id: "work", machine: "work", title: "work"))
        #expect(ItemWindows.menuTitle(.machines) == "Open Machine in New Window")
        #expect(ItemWindows.menuTitle(.containers) == "Open Container in New Window")
        // ⌘I is free on every page (no page command takes it).
        #expect(!RootCommands.all.contains { RootCommands.chord($0) == "command+i" })
    }

    /// Parity B1: the status menu's Help submenu lists the Help menu's items and runs them as the Help menu does.
    @Test func CASE_ROOT_46_statusMenuHelp() async {
        let opened = LockIsolated<[URL]>([])
        let store = makeStore { $0.hostClient.openURL = { url in opened.withValue { $0.append(url) } } }
        await store.send(.settingsWindowKeyChanged(false))
        // Every item shows: the project's links go to the shared Brand repo (D-041).
        #expect(store.state.menuBar.helpItems.map(\.title) == HelpItem.allCases.map(\.title))
        await store.send(.menuBar(.helpTapped(HelpItem.colimaDocs.commandID)))
        await store.receive(\.menuBar.delegate)
        await store.receive(\.shell.helpTapped)
        await store.finish()
        #expect(opened.value.map(\.absoluteString) == ["https://github.com/abiosoft/colima"])
    }
}
