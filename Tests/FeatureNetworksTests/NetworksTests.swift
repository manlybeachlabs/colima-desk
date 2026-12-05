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
        #expect(NetworksView.rowLine(shop) == "bridge · 172.20.0.0/16 · 2 containers")
        #expect(NetworksView.rowLine(backup) == "bridge · 172.20.0.0/16 · no containers")
        #expect(NetworksView.rowLine(net("x", containers: ["a"])) == "bridge · 172.20.0.0/16 · 1 container")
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
        // The machine stopped while the page was away: appearing again says so; started again, the next appearance lists it.
        let running = LockIsolated(false)
        var away = NetworksFeature.State(phase: .loaded, networks: [bridge], loadedMachine: "default")
        away.$machine.withLock { $0 = "default" }
        let stopped = TestStore(initialState: away) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in
                if running.value { return all }
                throw DeskError.machineNotRunning("default")
            }
            $0.continuousClock = TestClock()
        }
        await stopped.send(.onAppear)
        await stopped.receive(\.listResponse) { $0.phase = .noMachine; $0.networks = [] }
        stopped.exhaustivity = .off
        await stopped.skipInFlightEffects()
        running.setValue(true)
        await stopped.send(.onAppear) { $0.phase = .loading }
        await stopped.receive(\.listResponse) { $0.phase = .loaded; $0.networks = all }
        // Loading shows while a first load runs.
        var first = NetworksFeature.State()
        first.$machine.withLock { $0 = "default" }
        let loading = TestStore(initialState: first) { NetworksFeature() } withDependencies: { $0.networksClient.list = { _ in all } }
        await loading.send(.onAppear) { $0.phase = .loading }
        await loading.receive(\.listResponse) { $0.phase = .loaded; $0.networks = all; $0.loadedMachine = "default" }
    }

    @Test func S03_noMachine() async {
        var state = NetworksFeature.State()
        state.$machine.withLock { $0 = nil }
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
        }
        await store.send(.onAppear) { $0.phase = .noMachine }
        await store.send(.openMachinesTapped)
        #expect(opened.value == [NavigationRequest(page: .machines)])
        // A stopped machine answers machineNotRunning: the same state.
        var stopped = NetworksFeature.State()
        stopped.$machine.withLock { $0 = "work" }
        let second = TestStore(initialState: stopped) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in throw DeskError.machineNotRunning("work") }
            $0.continuousClock = TestClock()
        }
        await second.send(.onAppear) { $0.phase = .loading }
        await second.receive(\.listResponse) { $0.phase = .noMachine; $0.loadedMachine = "work" }
        second.exhaustivity = .off
        await second.skipInFlightEffects()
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
        let error = DeskError(.dockerUnreachable, "Docker is not answering", recovery: "Check the machine")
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

    /// m3-rev-3-01: the machine stops under the open Networks page: the stream ends, the list is read again and the page says No machine.
    @Test func networks_S23_machineStopsUnderTheOpenPage() async {
        let clock = TestClock()
        let running = LockIsolated(true)
        let store = loadedStore(selection: shop.id) {
            $0.continuousClock = clock
            $0.networksClient.list = { _ in
                if !running.value { throw DeskError.machineNotRunning("default") }
                return all
            }
            $0.containersClient.events = { _ in AsyncThrowingStream { $0.finish() } }
        }
        store.exhaustivity = .off
        running.setValue(false)
        await store.send(.eventsStarted)
        await store.receive(\.eventsReloadDue)
        await store.receive(\.listResponse)
        #expect(store.state.phase == .noMachine && store.state.networks.isEmpty)
        running.setValue(true)
        await clock.advance(by: .seconds(3))
        await store.receive(\.recheckMachine)
        await store.receive(\.listResponse)
        #expect(store.state.phase == .loaded)
        await store.send(.eventsStopped)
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
        typealias E = ResourceEmptyState
        #expect(E.title(.images, reason: .empty) == "No images")
        #expect(E.title(.volumes, reason: .empty) == "No volumes")
        #expect(E.title(.networks, reason: .empty) == "No networks")
        #expect(E.button(.images, reason: .empty) == "Pull Image")
        #expect(E.button(.volumes, reason: .empty) == "New Volume")
        #expect(E.button(.networks, reason: .empty) == "New Network")
        for resource in E.Resource.allCases {
            #expect(E.title(resource, reason: .noMachine) == "No machine running")
            #expect(E.button(resource, reason: .noMachine) == "Open Machines")
            #expect(E.sentence(resource, reason: .noMachine) == "Start a machine to see its \(resource.rawValue).")
            #expect(!E.sentence(resource, reason: .empty).hasSuffix("  "))
        }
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
    // A machine that starts while the page says "No machine" shows its list without a tap: the page looks again every 3 seconds.
    let running = LockIsolated(false)
    let clock = TestClock()
    var state = NetworksFeature.State()
    state.$machine.withLock { $0 = "default" }
    let store = TestStore(initialState: state) { NetworksFeature() } withDependencies: {
        $0.networksClient.list = { _ in
            if running.value { return [] }
            throw DeskError.machineNotRunning("default")
        }
        $0.continuousClock = clock
    }
    store.exhaustivity = .off
    await store.send(.onAppear)
    await store.receive(\.listResponse)
    #expect(store.state.phase == .noMachine)
    await clock.advance(by: .seconds(3))
    await store.receive(\.recheckMachine)
    await store.receive(\.listResponse)
    #expect(store.state.phase == .noMachine)
    running.setValue(true)
    await clock.advance(by: .seconds(3))
    await store.receive(\.recheckMachine)
    await store.receive(\.listResponse)
    #expect(store.state.phase == .loaded)
}
