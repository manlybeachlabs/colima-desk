import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureVolumes

private let epoch = Date(timeIntervalSince1970: 1_780_000_000)
private let db = Volume(name: "shop_db-data", created: epoch, sizeBytes: 412_000_000, usedBy: ["shop-db-1"])
private let scratch = Volume(name: "scratch", created: epoch, sizeBytes: 4_000_000)
private let cache = Volume(name: "cache", created: epoch, sizeBytes: 1_000_000)
private let boom = DeskError(.dockerUnreachable, "Docker does not answer")

@MainActor
private func store(_ state: VolumesFeature.State = VolumesFeature.State(machine: "default"), _ volumes: VolumesClient = VolumesClient(), containers: ContainersClient = ContainersClient(),
                   navigator: NavigatorClient = NavigatorClient()) -> TestStoreOf<VolumesFeature> {
    var state = state
    if state.machine != nil { state.$selectedMachine.withLock { $0 = state.machine } }
    let store = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.hostClient = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in })
        $0.volumesClient = volumes
        $0.containersClient = containers
        $0.navigator = navigator
        $0.continuousClock = ImmediateClock()
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    return store
}

private func listing(_ list: [Volume]) -> VolumesClient {
    var client = VolumesClient()
    client.list = { _ in list }
    return client
}

private func loaded(_ list: [Volume], selection: String? = nil, dialog: VolumesFeature.Dialog? = nil) -> VolumesFeature.State {
    VolumesFeature.State(machine: "default", status: .loaded, volumes: list, selection: selection, dialog: dialog)
}

@MainActor @Test func volumes_S01_loadsList() async {
    let s = store(VolumesFeature.State(machine: "default"), listing([scratch, db]))
    await s.send(.onAppear) { $0.status = .loading }
    await s.receive(\.loaded) { $0.status = .loaded; $0.volumes = [db, scratch].sorted(by: VolumesFeature.State.byName).reduce(into: []) { $0.append($1) } }
    #expect(s.state.subtitle == "2 volumes · 416.0 MB" || s.state.subtitle.hasPrefix("2 volumes"))
    await s.finish()
}

@Test func volumes_S02_sizeWords() {
    #expect(VolumesFeature.State(machine: "default", status: .loaded, volumes: [scratch]).subtitle == "1 volume · 4 MB")
    #expect(VolumesFeature.State(machine: "default", status: .loading).subtitle == "Loading")
    #expect(VolumesFeature.State(machine: "default", status: .loaded).subtitle == "No volumes")
}

@Test func volumes_S02_rowsSortedWithUsage() {
    let state = VolumesFeature.State(machine: "default", status: .loaded, volumes: [scratch, db, cache])
    #expect(state.volumes.map(\.name) == ["cache", "scratch", "shop_db-data"])
    #expect(state.unused.map(\.name) == ["cache", "scratch"])
    #expect(state.unusedBytes == 5_000_000)
}

@Test func volumes_S03_searchFilters() {
    var state = VolumesFeature.State(machine: "default", status: .loaded, volumes: [scratch, db, cache])
    _ = VolumesFeature().reduce(into: &state, action: .queryChanged("SHOP"))
    #expect(state.visible.map(\.name) == ["shop_db-data"])
    _ = VolumesFeature().reduce(into: &state, action: .queryChanged("zzz"))
    #expect(state.visible.isEmpty)
    _ = VolumesFeature().reduce(into: &state, action: .clearQueryTapped)
    #expect(state.visible.count == 3)
}

@MainActor @Test func volumes_S04_emptyState() async {
    let s = store(VolumesFeature.State(machine: "default"), listing([]))
    await s.send(.onAppear)
    await s.receive(\.loaded) { $0.status = .loaded }
    #expect(s.state.volumes.isEmpty)
    #expect(s.state.subtitle == "No volumes")
    await s.finish()
}

@MainActor @Test func volumes_S05_errorAndRetry() async {
    var client = VolumesClient()
    client.list = { _ in throw boom }
    let s = store(VolumesFeature.State(machine: "default"), client)
    await s.send(.onAppear)
    await s.receive(\.loadFailed) { $0.status = .failed(boom) }
    s.dependencies.volumesClient = listing([scratch])
    await s.send(.retryTapped) { $0.status = .loading }
    await s.receive(\.loaded)
    #expect(s.state.status == .loaded)
    #expect(s.state.volumes.count == 1)
    await s.finish()
}

@MainActor @Test func volumes_S06_selectShowsDetails() async {
    let s = store(loaded([scratch, db]))
    await s.send(.rowTapped("shop_db-data")) { $0.selection = "shop_db-data" }
    #expect(s.state.selected?.usedBy == ["shop-db-1"])
}

@MainActor @Test func volumes_S07_closeClearsSelection() async {
    let s = store(loaded([db], selection: "shop_db-data"))
    await s.send(.closeDetailTapped) { $0.selection = nil }
}

@MainActor @Test func volumes_S08_sheetOpens() async {
    let s = store(loaded([scratch]))
    await s.send(.newVolumeTapped)
    #expect(s.state.create?.name == "")
    #expect(s.state.create?.canCreate == false)
    #expect(s.state.create?.existing == ["scratch"])
    await s.send(.create(.presented(.cancelTapped)))
    await s.receive(\.create.presented.delegate)
    #expect(s.state.create == nil)
}

@Test func volumes_S09_nameValidation() {
    let existing: Set<String> = ["scratch"]
    #expect(NewVolumeFeature.problem(for: "", existing: existing) == nil)
    #expect(NewVolumeFeature.problem(for: "a", existing: existing) == "Use at least two characters")
    #expect(NewVolumeFeature.problem(for: "-ab", existing: existing) == "Start with a letter or a digit")
    #expect(NewVolumeFeature.problem(for: "my data", existing: existing) == "Use letters, digits, dot, dash and underscore only")
    #expect(NewVolumeFeature.problem(for: "scratch", existing: existing) == "A volume named scratch already exists")
    #expect(NewVolumeFeature.problem(for: "cache_1.data-2", existing: existing) == nil)
    #expect(NewVolumeFeature.State(machine: "m", name: "ab").canCreate)
    #expect(!NewVolumeFeature.State(machine: "m", name: "a b").canCreate)
}

@MainActor @Test func volumes_S10_createAddsAndSelects() async {
    var client = VolumesClient()
    client.create = { _, name in Volume(name: name, created: epoch, sizeBytes: 0) }
    let s = store(loaded([scratch]), client)
    await s.send(.newVolumeTapped)
    await s.send(.create(.presented(.nameChanged("cache-data"))))
    await s.send(.create(.presented(.createTapped)))
    await s.receive(\.create.presented.created)
    await s.receive(\.create.presented.delegate)
    #expect(s.state.create == nil)
    #expect(s.state.selection == "cache-data")
    #expect(s.state.volumes.map(\.name) == ["cache-data", "scratch"])
    await s.receive(\.toastCleared)
    #expect(s.state.toast == nil)
}

@MainActor @Test func volumes_S10_toastClears() async {
    let s = store(loaded([db], selection: "shop_db-data"))
    await s.send(.copyMountpointTapped) { $0.toast = "Mountpoint copied" }
    await s.receive(\.toastCleared) { $0.toast = nil }
}

@MainActor @Test func volumes_S11_createFailureKeepsSheet() async {
    var client = VolumesClient()
    client.create = { _, _ in throw boom }
    let s = store(loaded([]), client)
    await s.send(.newVolumeTapped)
    await s.send(.create(.presented(.nameChanged("cache"))))
    await s.send(.create(.presented(.createTapped)))
    await s.receive(\.create.presented.createFailed)
    #expect(s.state.create?.failure == "Docker does not answer")
    #expect(s.state.create?.problem == "Docker does not answer")
    #expect(s.state.create?.name == "cache")
    #expect(s.state.create?.isCreating == false)
}

@MainActor @Test func volumes_S12_deleteUnused() async {
    var client = VolumesClient()
    client.remove = { _, name, force in #expect(name == "scratch"); #expect(!force) }
    let s = store(loaded([scratch, db], selection: "scratch"), client)
    await s.send(.deleteTapped("scratch")) { $0.dialog = .confirmDelete("scratch") }
    await s.send(.confirmDeleteTapped) { $0.dialog = nil }
    await s.receive(\.deleted)
    #expect(s.state.volumes.map(\.name) == ["shop_db-data"])
    #expect(s.state.selection == nil)
    await s.receive(\.toastCleared)
}

@MainActor @Test func volumes_S12_deleteFailureShowsReason() async {
    var client = VolumesClient()
    client.remove = { _, _, _ in throw boom }
    let s = store(loaded([scratch], dialog: .confirmDelete("scratch")), client)
    await s.send(.confirmDeleteTapped)
    await s.receive(\.deleteFailed)
    #expect(s.state.volumes.count == 1)
    await s.receive(\.toastCleared)
}

@MainActor @Test func volumes_S13_cancelDelete() async {
    let s = store(loaded([scratch], dialog: .confirmDelete("scratch")))
    await s.send(.dialogDismissed) { $0.dialog = nil }
    #expect(s.state.volumes.count == 1)
}

@MainActor @Test func volumes_S14_deleteInUseBlocked() async {
    let s = store(loaded([db]))
    await s.send(.deleteTapped("shop_db-data")) { $0.dialog = .blocked("shop_db-data", users: ["shop-db-1"]) }
    await s.send(.confirmDeleteTapped)   // no client call: testValue would fail the test
    #expect(s.state.volumes.count == 1)
}

@MainActor @Test func volumes_S15_pruneFreesSpace() async {
    var client = VolumesClient()
    client.prune = { _ in PruneResult(deleted: ["scratch"], reclaimedBytes: 4_000_000) }
    let s = store(loaded([scratch, db], selection: "scratch"), client)
    await s.send(.pruneTapped) { $0.dialog = .confirmPrune(count: 1, bytes: 4_000_000) }
    await s.send(.confirmPruneTapped) { $0.dialog = nil }
    await s.receive(\.pruned) { $0.toast = "Removed 1 volume · freed 4 MB" }
    #expect(s.state.volumes.map(\.name) == ["shop_db-data"])
    #expect(s.state.selection == nil)
    await s.receive(\.toastCleared)
}

@MainActor @Test func volumes_S15_pruneFailureShowsReason() async {
    var client = VolumesClient()
    client.prune = { _ in throw boom }
    let s = store(loaded([scratch], dialog: .confirmPrune(count: 1, bytes: 1)), client)
    await s.send(.confirmPruneTapped)
    await s.receive(\.pruneFailed)
    #expect(s.state.volumes.count == 1)
    await s.receive(\.toastCleared)
}

@MainActor @Test func volumes_S16_nothingToPrune() async {
    let s = store(loaded([db]))
    await s.send(.pruneTapped)
    #expect(s.state.dialog == nil)
}

@MainActor @Test func volumes_S17_copyMountpoint() async {
    // The copy goes through hostClient (a reducer never touches the pasteboard); the menu command sends the same action.
    let copied = LockIsolated<[String]>([])
    let s = store(loaded([db], selection: "shop_db-data"))
    s.dependencies.hostClient = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { text in copied.withValue { $0.append(text) } })
    await s.send(.menuCommand(VolumesCommands.copyMountpoint)) { _ in }
    await s.receive(\.copyMountpointTapped) { $0.toast = "Mountpoint copied" }
    #expect(copied.value == ["/var/lib/docker/volumes/shop_db-data/_data"])
    await s.receive(\.toastCleared)
    await s.finish()
}

@MainActor @Test func volumes_S18_showContainer() async {
    // The name is looked up in the machine's containers and the page opens on that container's id.
    let opened = LockIsolated<[NavigationRequest]>([])
    var containers = ContainersClient()
    containers.list = { _ in
        [Container(id: "c0ffee", name: "shop-db-1", image: "postgres:16", state: .running, status: "Up", created: epoch)]
    }
    let s = store(loaded([db], selection: "shop_db-data"), containers: containers, navigator: NavigatorClient(open: { r in opened.withValue { $0.append(r) } }, requests: { .finished }))
    await s.send(.showContainerTapped("shop-db-1"))
    await s.finish()
    #expect(opened.value == [NavigationRequest(page: .containers, selection: "c0ffee")])
}

@MainActor @Test func volumes_S19_machineSwitchReloads() async {
    let asked = LockIsolated<[String]>([])
    var client = VolumesClient()
    client.list = { m in asked.withValue { $0.append(m) }; return [cache] }
    let s = store(loaded([db], selection: "shop_db-data"), client)
    await s.send(.machineChanged("work")) { $0.machine = "work"; $0.selection = nil; $0.status = .loading }
    await s.receive(\.loaded)
    #expect(asked.value == ["work"])
    #expect(s.state.volumes.map(\.name) == ["cache"])
    await s.send(.machineChanged(nil))
    await s.finish()
}

@MainActor @Test func volumes_S19_noMachineShowsTheSharedEmptyState() async {
    // A cleared machine empties the page (it keeps nothing of the old machine); a stopped one says the same.
    var stopped = VolumesClient()
    stopped.list = { _ in throw DeskError(.machineNotRunning, "Machine work is not running") }
    let s = store(loaded([db], selection: "shop_db-data"), stopped)
    await s.send(.machineChanged(nil)) { $0.machine = nil; $0.volumes = []; $0.selection = nil; $0.status = .noMachine }
    #expect(s.state.subtitle == "No machine")
    await s.send(.machineChanged("work")) { $0.machine = "work"; $0.status = .loading }
    await s.receive(\.loadFailed) { $0.status = .noMachine }
    // With no machine selected at all, appearing does not invent one named "default".
    var state = VolumesFeature.State()
    state.$selectedMachine.withLock { $0 = nil }
    let fresh = store(state)
    await fresh.send(.onAppear) { $0.status = .noMachine }
    await fresh.finish()
}

@MainActor @Test func volumes_S19_noMachineLooksAgainUntilTheMachineRuns() async {
    // A machine that starts while the page says "No machine" shows its list without a tap: the page looks again every 3 seconds.
    let running = LockIsolated(false)
    var client = VolumesClient()
    client.list = { _ in
        if running.value { return [db] }
        throw DeskError.machineNotRunning("default")
    }
    let clock = TestClock()
    var state = VolumesFeature.State(machine: "default")
    state.$selectedMachine.withLock { $0 = "default" }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient = client
        $0.continuousClock = clock
    }
    s.exhaustivity = .off
    await s.send(.onAppear)
    await s.receive(\.loadFailed)
    #expect(s.state.status == .noMachine)
    await clock.advance(by: .seconds(3))
    await s.receive(\.recheckMachine)
    await s.receive(\.loadFailed)
    #expect(s.state.status == .noMachine)
    running.setValue(true)
    await clock.advance(by: .seconds(3))
    await s.receive(\.recheckMachine)
    await s.receive(\.loaded)
    #expect(s.state.status == .loaded)
    #expect(s.state.volumes.map(\.name) == ["shop_db-data"])
    await s.skipInFlightEffects()
}

/// m3-rev-3-01: the machine stops under the open Volumes page: the event stream ends, the list is read again and the page says No machine.
@MainActor @Test func volumes_S22_machineStopsUnderTheOpenPage() async {
    let clock = TestClock()
    let running = LockIsolated(true)
    var client = VolumesClient()
    client.list = { _ in
        if !running.value { throw DeskError.machineNotRunning("default") }
        return [db, scratch]
    }
    var containers = ContainersClient()
    containers.events = { _ in AsyncThrowingStream { $0.finish() } }
    var state = loaded([db, scratch])
    state.$selectedMachine.withLock { $0 = "default" }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient = client
        $0.containersClient = containers
        $0.continuousClock = clock
    }
    s.exhaustivity = .off
    running.setValue(false)
    await s.send(.eventsStarted)
    await s.receive(\.eventsReloadDue)
    await s.receive(\.loadFailed)
    #expect(s.state.status == .noMachine && s.state.volumes.isEmpty)
    running.setValue(true)
    await clock.advance(by: .seconds(5))
    await s.receive(\.eventsReloadDue)
    await s.receive(\.loaded)
    #expect(s.state.status == .loaded && s.state.volumes.count == 2)
    await s.send(.eventsStopped)
}

/// m3-rev-3-09: Volumes has a Refresh menu command (⌘R) that reads the list again.
@MainActor @Test func volumes_S23_refreshMenuCommandReloads() async {
    let calls = LockIsolated(0)
    var client = VolumesClient()
    client.list = { _ in calls.withValue { $0 += 1 }; return [db] }
    let s = store(loaded([db]), client)
    await s.send(.menuCommand(VolumesCommands.refresh))
    await s.receive(\.retryTapped)
    await s.receive(\.loaded)
    #expect(calls.value == 1)
    #expect(VolumesCommands.commands.contains { $0.id == VolumesCommands.refresh && $0.menu == .view && $0.key == "r" })
}
