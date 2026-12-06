import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureNetworks

private let date = Date(timeIntervalSince1970: 1_780_000_000)

private func net(_ name: String, containers: [String] = [], driver: String = "bridge") -> Network {
    Network(id: "id-\(name)", name: name, driver: driver, subnet: "172.20.0.0/16", containers: containers, created: date)
}

private let bridge = net("bridge", containers: ["redis"])
private let shop = net("shop_default", containers: ["shop-web-1", "shop-db-1"])
private let backup = net("backup_net")
private let scratch = net("scratch_net")
private let all = [bridge, shop, backup, scratch]

@MainActor
private func loadedStore(networks: [Network] = all, selection: String? = nil, machine: String? = "default",
                         configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<NetworksFeature> {
    var state = NetworksFeature.State(phase: .loaded, networks: networks, loadedMachine: machine, selection: selection)
    state.$machine.withLock { $0 = machine }
    return TestStore(initialState: state) { NetworksFeature() } withDependencies: {
        $0.continuousClock = ImmediateClock()
        configure(&$0)
    }
}

@MainActor
@Suite struct NetworksTests {
    @Test func S01_listRows() async {
        let store = TestStore(initialState: NetworksFeature.State()) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { machine in
                #expect(machine == "default")
                return all
            }
        }
        store.state.$machine.withLock { $0 = "default" }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.listResponse) {
            $0.phase = .loaded
            $0.networks = all
            $0.loadedMachine = "default"
        }
        // The row says one fact, the subnet (OrbStack; driver and containers are in the detail); without a subnet, the driver.
        #expect(NetworksView.rowLine(shop) == "172.20.0.0/16")
        #expect(NetworksView.rowLine(Network(id: "h", name: "host", driver: "host", created: date)) == "host")
        #expect(NetworksView.subtitle(total: 4, shown: 4, filtering: false) == "4 networks")
        #expect(NetworksView.subtitle(total: 1, shown: 1, filtering: false) == "1 network")
        #expect(bridge.isBuiltIn && !shop.isBuiltIn)
    }

    @Test func S02_loadingAndRefresh() async {
        let calls = LockIsolated(0)
        var state = NetworksFeature.State(phase: .loaded, networks: [bridge], loadedMachine: "default")
        state.$machine.withLock { $0 = "default" }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in calls.withValue { $0 += 1 }; return all }
        }
        // Appearing again with the same machine keeps the list and refreshes it quietly (no Loading in between).
        await store.send(.onAppear)
        await store.receive(\.listResponse) { $0.networks = all }
        await store.send(.refreshTapped)
        await store.receive(\.listResponse)
        #expect(calls.value == 2)
        // The machine stopped while the page was away: appearing again asks nothing (the engine-off state speaks); started again, the
        // list comes back quietly (no Loading in between, T12).
        var away = NetworksFeature.State(phase: .loaded, networks: [bridge], loadedMachine: "default")
        away.$machine.withLock { $0 = "default" }
        away.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        let stopped = TestStore(initialState: away) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in all }
        }
        await stopped.send(.onAppear)
        await stopped.send(.engineChanged)
        stopped.state.$engine.withLock { $0 = .running(machine: "default") }
        await stopped.send(.engineChanged)
        await stopped.receive(\.listResponse) { $0.networks = all }
        // Loading shows while a first load runs.
        var first = NetworksFeature.State()
        first.$machine.withLock { $0 = "default" }
        let loading = TestStore(initialState: first) { NetworksFeature() } withDependencies: { $0.networksClient.list = { _ in all } }
        await loading.send(.onAppear) { $0.phase = .loading }
        await loading.receive(\.listResponse) { $0.phase = .loaded; $0.networks = all; $0.loadedMachine = "default" }
    }

    @Test func S03_noMachine() async {
        // No machine at all: the page asks Docker nothing and offers the default machine in place (D-037).
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = nil }
        state.$engine.withLock { $0 = .noMachine }
        let opened = LockIsolated<[NavigationRequest]>([])
        let created = LockIsolated<[MachineConfig]>([])
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
            $0.machinesClient.create = { config in created.withValue { $0.append(config) } }
            $0.hostClient.memoryBytes = { 8 << 30 }
        }
        await store.send(.onAppear)
        #expect(store.state.engine.offKind == .noMachine)
        await store.send(.engineOff(.createDefault))
        await store.finish()
        #expect(created.value == [.recommended(hostMemoryBytes: 8 << 30, activate: true)])
        await store.send(.engineOff(.customize))
        await store.send(.engineOff(.machines))
        await store.send(.openMachinesTapped)
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .machines, selection: "new?name=default"), NavigationRequest(page: .machines), NavigationRequest(page: .machines)])
        // A stopped machine with another running: Show work opens this page for work.
        var stopped = NetworksFeature.State()
        stopped.$machine.withLock { $0 = "default" }
        stopped.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: "work") }
        let other = TestStore(initialState: stopped) { NetworksFeature() } withDependencies: {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
        }
        await other.send(.onAppear)
        await other.send(.engineOff(.showOther))
        await other.finish()
        #expect(opened.value.last == NavigationRequest(page: .networks, machine: "work"))
    }

    @Test func S04_emptyList() async {
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = "default" }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: { $0.networksClient.list = { _ in [] } }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.listResponse) { $0.phase = .loaded; $0.loadedMachine = "default" }
        await store.send(.newTapped) { $0.create = CreateNetworkFeature.State(machine: "default") }
    }

    @Test func S05_failureAndRetry() async {
        let error = DeskError(.commandFailed, "Docker refused the list", recovery: "Check the machine")
        let fail = LockIsolated(true)
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = "default" }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in if fail.value { throw error }; return all }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(\.listResponse) { $0.phase = .failed(error); $0.loadedMachine = "default" }
        fail.setValue(false)
        await store.send(.refreshTapped) { $0.phase = .loading }
        await store.receive(\.listResponse) { $0.phase = .loaded; $0.networks = all }
    }

    @Test func S06_selectShowsDetail() async {
        let store = loadedStore()
        await store.send(.select(shop.id)) { $0.selection = shop.id }
        #expect(store.state.selected == shop)
        await store.send(.select(shop.id)) { $0.selection = nil }
        await store.send(.select(shop.id)) { $0.selection = shop.id }
        await store.send(.closeDetail) { $0.selection = nil }
    }

    @Test func S07_attachedContainers() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = loadedStore(selection: shop.id) {
            $0.containersClient.list = { _ in [Container(id: "c-web", name: "shop-web-1", image: "web", state: .running, status: "Up", created: date)] }
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
        }
        await store.send(.openContainerTapped("shop-web-1"))
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .containers, selection: "c-web")])
        // A name the list does not know is passed on as it is.
        await store.send(.openContainerTapped("gone"))
        await store.finish()
        #expect(opened.value.last == NavigationRequest(page: .containers, selection: "gone"))
        #expect(backup.containers.isEmpty)
    }

    @Test func S08_builtInNotDeletable() async {
        let store = loadedStore(selection: bridge.id)
        await store.send(.deleteTapped(bridge.id))
        #expect(store.state.confirmingDelete == nil)
        for name in ["host", "none"] {
            let other = net(name)
            let s = loadedStore(networks: [other])
            await s.send(.deleteTapped(other.id))
        }
    }

    @Test func S09_deleteConfirmed() async {
        let removed = LockIsolated<[String]>([])
        let store = loadedStore(selection: backup.id) {
            $0.networksClient.remove = { machine, id in removed.withValue { $0.append("\(machine)/\(id)") } }
        }
        await store.send(.deleteTapped(backup.id)) { $0.confirmingDelete = backup.id }
        await store.send(.deleteConfirmed) { $0.confirmingDelete = nil; $0.isWorking = true }
        await store.receive(\.deleteResponse) {
            $0.isWorking = false
            $0.networks = [bridge, shop, scratch]
            $0.selection = nil
            $0.toast = "Deleted backup_net"
        }
        await store.receive(\.toastExpired) { $0.toast = nil }
        #expect(removed.value == ["default/id-backup_net"])
    }

    @Test func S10_deleteCancelled() async {
        let store = loadedStore(selection: backup.id)
        await store.send(.deleteTapped(backup.id)) { $0.confirmingDelete = backup.id }
        await store.send(.deleteCancelled) { $0.confirmingDelete = nil }
        #expect(store.state.networks == all)
    }

    @Test func S11_deleteInUse() async {
        // A network with containers is blocked before anything is asked (m3-rev-3-05): the engine is never called.
        let store = loadedStore(selection: shop.id) { $0.networksClient.remove = { _, _ in Issue.record("remove must not be called"); throw DeskError(.inUse, "x") } }
        await store.send(.deleteTapped(shop.id)) { $0.blockedDelete = shop.id }
        #expect(store.state.confirmingDelete == nil && store.state.blocked?.containers == ["shop-web-1", "shop-db-1"])
        await store.send(.blockedDismissed) { $0.blockedDelete = nil }
        // A delete that still reaches the engine and is refused (containers joined meanwhile) shows the engine's sentence as a notice.
        let error = DeskError(.inUse, "Network backup_net is in use by late-1", recovery: "Stop or disconnect the containers on this network first")
        let late = loadedStore(selection: backup.id) { $0.networksClient.remove = { _, _ in throw error } }
        await late.send(.deleteTapped(backup.id)) { $0.confirmingDelete = backup.id }
        await late.send(.deleteConfirmed) { $0.confirmingDelete = nil; $0.isWorking = true }
        await late.receive(\.deleteResponse) { $0.isWorking = false; $0.notice = error }
        await late.send(.dismissNotice) { $0.notice = nil }
    }

    @Test func networks_S22_blockedShowContainerOpensTheContainersPage() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = loadedStore(selection: shop.id) {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
            $0.containersClient.list = { _ in [] }
        }
        store.exhaustivity = .off
        await store.send(.deleteTapped(shop.id))
        await store.send(.blockedShowContainerTapped)
        await store.receive(\.openContainerTapped)
        #expect(store.state.blockedDelete == nil)
        #expect(opened.value.first?.page == .containers && opened.value.first?.selection == "shop-db-1")
    }

    /// m3-rev-3-01, r4-01: the machine stops under the open Networks page: the stream ends and the list is read again; Docker's refusal is not
    /// an error (no "Cannot reach Docker" for 4 s before the stopped state): the list stays until the shell's engine state says stopped, then the
    /// engine-off state shows. Only a refusal that lasts `quietAfterStop` while the engine still reads as running is an error.
    @Test func networks_S23_machineStopsUnderTheOpenPage() async {
        let clock = TestClock()
        let now = LockIsolated(date)
        let store = loadedStore(selection: shop.id) {
            $0.continuousClock = clock
            $0.date = DateGenerator { now.value }
            $0.networksClient.list = { _ in throw DeskError(.dockerUnreachable, "Cannot reach Docker at /tmp/docker.sock") }
            $0.containersClient.events = { _ in AsyncThrowingStream { $0.finish() } }
        }
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        await store.send(.eventsStarted)
        await store.receive(\.eventsReloadDue)
        await store.receive(\.listResponse) { $0.unreachableSince = date }
        #expect(store.state.phase == .loaded && store.state.networks == all)
        await store.send(.eventsStopped)
        // The shell sees the stop: the engine-off state speaks; nothing is asked of Docker while it is off.
        store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await store.send(.engineChanged)
        await store.send(.eventsReloadDue)
        #expect(store.state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
        // Engine still reads as running 10 s later: then it is an error.
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        now.setValue(date + 11)
        await store.send(.refreshTapped)
        await store.receive(\.listResponse) { $0.phase = .failed(DeskError(.dockerUnreachable, "Cannot reach Docker at /tmp/docker.sock")); $0.networks = [] }
    }

    /// Start in place: the stopped machine's Start button starts it; the progress comes through the shell's engine state.
    @Test func networks_S24_startInPlace() async {
        let started = LockIsolated<[String]>([])
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = "default" }
        state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
            $0.date = DateGenerator { date + 12 }
        }
        await store.send(.engineOff(.start))
        await store.finish()
        #expect(started.value == ["default"])
        // Starting keeps the same calm layout: the step line, no buttons, no Loading.
        var op = DeskOperation(kind: .start, machine: "default", state: .running, started: date)
        op.steps = [OperationStep(step: .docker, status: .running, started: date)]
        store.state.$engine.withLock { $0 = .starting(machine: "default", progress: OperationProgress(op, now: date + 12)) }
        await store.send(.engineChanged) { $0.startSeen = DockerWait(machine: "default", since: date) }
        #expect(store.state.engine.offKind == .starting(machine: "default", step: "Starting Docker…", elapsed: "0:12"))
    }

    /// Parity N3: the Sort menu orders the rows by name or driver (A to Z first) or created (newest first); the same field again turns the
    /// direction round; the search keeps the order.
    @Test func networks_S28_sortMenu() async {
        let mac = Network(id: "m", name: "lan", driver: "macvlan", created: date + 50)
        let new = Network(id: "n", name: "zeta_net", created: date + 100)
        let store = loadedStore(networks: all + [mac, new])
        #expect(store.state.visibleNetworks.map(\.name) == ["backup_net", "bridge", "lan", "scratch_net", "shop_default", "zeta_net"])
        await store.send(.sortTapped(.created)) { $0.sort = .created; $0.ascending = false }
        #expect(store.state.visibleNetworks.prefix(2).map(\.name) == ["zeta_net", "lan"])
        await store.send(.sortTapped(.driver)) { $0.sort = .driver; $0.ascending = true }
        #expect(store.state.visibleNetworks.last?.name == "lan")
        await store.send(.sortTapped(.driver)) { $0.ascending = false }
        #expect(store.state.visibleNetworks.first?.name == "lan")
        await store.send(.filterChanged("net")) { $0.filter = "net" }
        #expect(store.state.visibleNetworks.map(\.name) == ["zeta_net", "scratch_net", "backup_net"])
        #expect(NetworkSort.allCases.map(\.title) == ["Name", "Driver", "Created"])
    }

    /// T12 (EV-01): between Colima saying running and Docker answering, the page keeps the starting state ("Starting Docker…" with the time
    /// since the start began) and asks again every second; never blank. The first list ends the wait.
    @Test func networks_S27_dockerGapKeepsTheStartingState() async {
        let clock = TestClock()
        let answers = LockIsolated(0)
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = "default" }
        var op = DeskOperation(kind: .start, machine: "default", state: .running, started: date)
        op.steps = [OperationStep(step: .docker, status: .running, started: date)]
        state.$engine.withLock { $0 = .starting(machine: "default", progress: OperationProgress(op, now: date + 8)) }
        let unreachable = DeskError(.dockerUnreachable, "Cannot reach Docker")
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.continuousClock = clock
            $0.date = DateGenerator { date + 8 }
            $0.networksClient.list = { _ in
                answers.withValue { $0 += 1 }
                if answers.value < 3 { throw unreachable }
                return all
            }
        }
        await store.send(.engineChanged) { $0.startSeen = DockerWait(machine: "default", since: date) }
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        await store.send(.engineChanged) {
            $0.startSeen = nil
            $0.dockerWait = DockerWait(machine: "default", since: date)
            $0.phase = .loading
        }
        #expect(store.state.dockerWait?.kind(now: date + 9) == .starting(machine: "default", step: "Starting Docker…", elapsed: "0:09"))
        await store.receive(\.listResponse) { $0.phase = .idle; $0.dockerWait?.firstRefusal = date + 8 }
        await clock.advance(by: .seconds(1))
        await store.receive(\.dockerWaitRetryDue) { $0.phase = .loading }
        await store.receive(\.listResponse) { $0.phase = .idle }
        await clock.advance(by: .seconds(1))
        await store.receive(\.dockerWaitRetryDue) { $0.phase = .loading }
        await store.receive(\.listResponse) { $0.dockerWait = nil; $0.networks = all; $0.loadedMachine = "default"; $0.phase = .loaded }
        // Docker refusing longer than the patience is an error, not an endless wait.
        var wait = DockerWait(machine: "default", since: date, firstRefusal: date)
        #expect(wait.refused(at: date + 59) != nil)
        wait.firstRefusal = date
        #expect(wait.refused(at: date + 61) == nil)
    }

    /// A background reload (events, appear) never shows Loading, also over an error (r4: `eventsReloadDue` set .loading).
    @Test func networks_S25_backgroundReloadNeverShowsLoading() async {
        let error = DeskError(.commandFailed, "Docker refused the list")
        var state = NetworksFeature.State(phase: .failed(error), networks: [], loadedMachine: "default")
        state.$machine.withLock { $0 = "default" }
        state.$engine.withLock { $0 = .running(machine: "default") }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in throw error }
        }
        await store.send(.eventsReloadDue)
        await store.receive(\.listResponse)
        await store.send(.onAppear)
        await store.receive(\.listResponse)
        // Before the shell's first read, the page shows nothing (no Loading, no "No machine").
        #expect(EngineState.unknown.offKind == nil && !EngineState.unknown.isKnownOff)
    }

    /// The sheet's networks.error surface drew "Loading networks…": back on the page, an error of the same machine stays on screen while
    /// it reads again; Try Again shows the loading line.
    @Test func networks_S05_errorStaysShownWhileItReadsAgainOnShow() async {
        let error = DeskError(.dockerUnreachable, "Docker is not answering on this machine")
        var state = NetworksFeature.State(phase: .failed(error), networks: [], loadedMachine: "default")
        state.$machine.withLock { $0 = "default" }
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.networksClient.list = { _ in all }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        #expect(store.state.phase == .failed(error))
        await store.receive(\.listResponse)
        #expect(store.state.phase == .loaded)
    }

    @Test func S12_createValidation() {
        var state = CreateNetworkFeature.State(machine: "default", takenNames: ["bridge"])
        #expect(!state.canSubmit && state.problem == nil)
        state.name = "bridge"
        #expect(state.problem == "A network named bridge already exists" && !state.canSubmit)
        state.name = "-bad"
        #expect(state.problem?.hasPrefix("Use letters") == true)
        state.name = "has space"
        #expect(state.problem?.hasPrefix("Use letters") == true)
        state.name = String(repeating: "a", count: 65)
        #expect(state.problem == "A network name has at most 64 characters")
        state.name = " backend "
        #expect(state.problem == nil && state.canSubmit && state.trimmedName == "backend")
        state.driverIndex = 2
        #expect(state.driver == "ipvlan")
        #expect(NetworksCommands.commands.map(\.id) == ["networks.new", "networks.prune", "networks.refresh"])
    }

    @Test func S12_createSheetOpens() async {
        let store = loadedStore()
        await store.send(.newTapped) { $0.create = CreateNetworkFeature.State(machine: "default", takenNames: all.map(\.name)) }
    }

    @Test func S13_createSucceeds() async {
        let made = net("backend")
        let args = LockIsolated<[String]>([])
        let store = loadedStore {
            $0.networksClient.create = { machine, name, driver in args.withValue { $0 = [machine, name, driver] }; return made }
        }
        await store.send(.newTapped) { $0.create = CreateNetworkFeature.State(machine: "default", takenNames: all.map(\.name)) }
        await store.send(\.create.presented.nameChanged, "backend") { $0.create?.name = "backend" }
        await store.send(\.create.presented.driverSelected, 1) { $0.create?.driverIndex = 1 }
        await store.send(\.create.presented.submit) { $0.create?.isCreating = true }
        await store.receive(\.create.presented.createResponse) { $0.create?.isCreating = false }
        await store.receive(\.create.presented.delegate) {
            $0.networks = all + [made]
            $0.selection = made.id
            $0.create = nil
            $0.toast = "Created backend"
        }
        await store.receive(\.toastExpired) { $0.toast = nil }
        #expect(args.value == ["default", "backend", "macvlan"])
    }

    @Test func S14_createFails() async {
        let error = DeskError(.commandFailed, "The engine refused the network")
        let store = loadedStore { $0.networksClient.create = { _, _, _ in throw error } }
        await store.send(.newTapped) { $0.create = CreateNetworkFeature.State(machine: "default", takenNames: all.map(\.name)) }
        await store.send(\.create.presented.nameChanged, "x") { $0.create?.name = "x" }
        await store.send(\.create.presented.submit) { $0.create?.isCreating = true }
        await store.receive(\.create.presented.createResponse) { $0.create?.isCreating = false; $0.create?.failure = error }
        await store.send(\.create.presented.nameChanged, "xy") { $0.create?.name = "xy"; $0.create?.failure = nil }
        await store.send(\.create.dismiss) { $0.create = nil }
    }

    @Test func S14_createCancelAndEmptySubmit() async {
        let store = loadedStore()
        await store.send(.newTapped) { $0.create = CreateNetworkFeature.State(machine: "default", takenNames: all.map(\.name)) }
        await store.send(\.create.presented.submit)   // empty name: nothing happens
        await store.send(\.create.presented.cancel)
        await store.receive(\.create.dismiss) { $0.create = nil }
    }

    @Test func S15_pruneRemoves() async {
        let store = loadedStore(selection: backup.id) {
            $0.networksClient.prune = { _ in PruneResult(deleted: ["backup_net", "scratch_net"]) }
        }
        #expect(store.state.unused == [backup, scratch])
        await store.send(.pruneTapped) { $0.confirmingPrune = true }
        await store.send(.pruneConfirmed) { $0.confirmingPrune = false; $0.isWorking = true }
        await store.receive(\.pruneResponse) {
            $0.isWorking = false
            $0.networks = [bridge, shop]
            $0.selection = nil
            $0.toast = "Removed 2 networks"
        }
        await store.receive(\.toastExpired) { $0.toast = nil }
    }

    @Test func S16_pruneNothing() async {
        let store = loadedStore(networks: [bridge, shop]) { $0.networksClient.prune = { _ in PruneResult() } }
        await store.send(.pruneTapped) { $0.confirmingPrune = true }
        await store.send(.pruneCancelled) { $0.confirmingPrune = false }
        await store.send(.pruneTapped) { $0.confirmingPrune = true }
        await store.send(.pruneConfirmed) { $0.confirmingPrune = false; $0.isWorking = true }
        await store.receive(\.pruneResponse) { $0.isWorking = false; $0.toast = "No unused networks" }
        await store.receive(\.toastExpired) { $0.toast = nil }
        #expect(NetworksView.pruneSentence(count: 0).hasPrefix("No network is unused"))
        #expect(NetworksView.pruneSentence(count: 1).hasPrefix("One network"))
        #expect(NetworksView.pruneSentence(count: 3).hasPrefix("3 networks"))
    }

    @Test func S16_pruneFails() async {
        let error = DeskError(.commandFailed, "Prune failed")
        let store = loadedStore { $0.networksClient.prune = { _ in throw error } }
        await store.send(.pruneTapped) { $0.confirmingPrune = true }
        await store.send(.pruneConfirmed) { $0.confirmingPrune = false; $0.isWorking = true }
        await store.receive(\.pruneResponse) { $0.isWorking = false; $0.notice = error }
    }

    @Test func S17_copyID() async {
        let copied = LockIsolated<[String]>([])
        let store = loadedStore(selection: shop.id) { $0.hostClient.copy = { text in copied.withValue { $0.append(text) } } }
        await store.send(.copyIDTapped)
        await store.finish()
        #expect(copied.value == ["id-shop_default"])
        let none = loadedStore()
        await none.send(.copyIDTapped)   // nothing selected: nothing copied
    }

    @Test func S18_filter() async {
        let store = loadedStore()
        await store.send(.filterChanged("shop")) { $0.filter = "shop" }
        #expect(store.state.visibleNetworks == [shop])
        await store.send(.filterChanged("172.20")) { $0.filter = "172.20" }
        #expect(store.state.visibleNetworks.count == 4)
        await store.send(.filterChanged("zzz")) { $0.filter = "zzz" }
        #expect(store.state.visibleNetworks.isEmpty)
        #expect(NetworksView.subtitle(total: 4, shown: 0, filtering: true) == "0 of 4 networks")
    }

    @Test func S18_machineChangeReloads() async {
        let other = [net("other_default")]
        let store = loadedStore(selection: shop.id) { $0.networksClient.list = { machine in machine == "work" ? other : all } }
        store.state.$machine.withLock { $0 = "work" }
        await store.send(.machineChanged) { $0.selection = nil; $0.phase = .loading }
        await store.receive(\.listResponse) { $0.phase = .loaded; $0.networks = other; $0.loadedMachine = "work" }
    }

    @Test func S19_resourceEmptyStates() {
        // One engine-off voice: every page says the same title and line but its noun (synthesis §5).
        let kinds: [EngineState] = [.noColima, .noMachine, .stopped(machine: "default", otherRunning: "work")]
        for engine in kinds {
            let kind = engine.offKind!
            let line = EngineOffWords.line(kind, noun: "networks")
            // The Kubernetes nouns say Kubernetes runs in the machine when it is stopped (SharedPiecesTests).
            for noun in ["containers", "images", "volumes", "activity"] + (kind == .stopped(machine: "default", otherRunning: "work") ? [] : ["pods", "services"]) {
                #expect(EngineOffWords.line(kind, noun: noun) == line.replacingOccurrences(of: "networks", with: noun))
            }
        }
        #expect(EngineOffWords.title(EngineState.stopped(machine: "default", otherRunning: nil).offKind!) == "default is stopped")
        #expect(EngineOffWords.line(.stopped(machine: "default", otherRunning: nil), noun: "networks") == "Docker runs inside this machine. Start it to see your networks.")
        #expect(NetworksView.emptyTitle == "No networks")
    }

    @Test func networks_S20_menuCommandsAndDeleteKeyReachThePage() async {
        // Each Networks menu item sends its page action; ⌘⌫ deletes the selected network and a built-in one stays.
        let store = loadedStore(selection: "id-scratch_net", configure: { $0.networksClient.list = { _ in all } })
        store.exhaustivity = .off
        await store.send(.menuCommand(NetworksCommands.new))
        await store.receive(\.newTapped)
        #expect(store.state.create != nil)
        await store.send(.create(.dismiss))
        await store.send(.menuCommand(NetworksCommands.prune))
        await store.receive(\.pruneTapped)
        #expect(store.state.confirmingPrune)
        await store.send(.pruneCancelled)
        await store.send(.deleteSelectedTapped)
        await store.receive(\.deleteTapped)
        #expect(store.state.confirmingDelete == "id-scratch_net")
        await store.send(.deleteCancelled)
        await store.send(.select("id-bridge"))
        await store.send(.deleteSelectedTapped)
        await store.receive(\.deleteTapped)
        #expect(store.state.confirmingDelete == nil)
        await store.send(.menuCommand(NetworksCommands.refresh))
        await store.receive(\.refreshTapped)
        await store.finish()
        #expect(Set(NetworksCommands.commands.map(\.id)) == [NetworksCommands.new, NetworksCommands.prune, NetworksCommands.refresh])
    }
}

@MainActor @Test func networks_S21_noMachineLooksAgainUntilTheMachineRuns() async {
    // A machine that starts under the engine-off page shows its list without a tap: the shell's engine state turns running and the page loads.
    let calls = LockIsolated(0)
    var state = NetworksFeature.State()
    state.$machine.withLock { $0 = "default" }
    state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
        $0.networksClient.list = { _ in calls.withValue { $0 += 1 }; return all }
    }
    await store.send(.onAppear)
    await store.send(.eventsReloadDue)
    #expect(calls.value == 0)
    store.state.$engine.withLock { $0 = .running(machine: "default") }
    await store.send(.engineChanged) { $0.phase = .loading }
    await store.receive(\.listResponse) { $0.phase = .loaded; $0.networks = all; $0.loadedMachine = "default" }
}
