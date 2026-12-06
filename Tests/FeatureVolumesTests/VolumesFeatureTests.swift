import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import Foundation
import Testing
@testable import FeatureVolumes

private let epoch = Date(timeIntervalSince1970: 1_780_000_000)
private let db = Volume(name: "shop_db-data", created: epoch, sizeBytes: 412_000_000, usedBy: ["shop-db-1"])
private let scratch = Volume(name: "scratch", created: epoch, sizeBytes: 4_000_000)
private let cache = Volume(name: "cache", created: epoch, sizeBytes: 1_000_000)
private let boom = DeskError(.commandFailed, "Docker refused the list")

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
    // An empty name is allowed: Docker picks one (OrbStack's sheet).
    #expect(s.state.create?.canCreate == true)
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
    #expect(s.state.create?.failure == "Docker refused the list")
    #expect(s.state.create?.problem == "Docker refused the list")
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
    // A cleared machine empties the page (it keeps nothing of the old machine); a machine known to be off is not asked: the engine-off state speaks.
    let calls = LockIsolated(0)
    var client = VolumesClient()
    client.list = { _ in calls.withValue { $0 += 1 }; return [db] }
    let s = store(loaded([db], selection: "shop_db-data"), client)
    await s.send(.machineChanged(nil)) { $0.machine = nil; $0.volumes = []; $0.selection = nil; $0.status = .idle }
    s.state.$engine.withLock { $0 = .stopped(machine: "work", otherRunning: nil) }
    await s.send(.machineChanged("work")) { $0.machine = "work"; $0.status = .idle }
    await s.send(.onAppear)
    await s.send(.eventsReloadDue)
    #expect(calls.value == 0)
    #expect(s.state.engine.offKind == .stopped(machine: "work", otherRunning: nil))
    await s.skipInFlightEffects()
}

@MainActor @Test func volumes_S19_noMachineLooksAgainUntilTheMachineRuns() async {
    // A machine that starts under the engine-off page shows its list without a tap: the engine state turns running and the page loads.
    var state = VolumesFeature.State(machine: "default")
    state.$selectedMachine.withLock { $0 = "default" }
    state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient.list = { _ in [db] }
    }
    s.state.$engine.withLock { $0 = .running(machine: "default") }
    await s.send(.engineChanged) { $0.status = .loading }
    await s.receive(\.loaded) { $0.status = .loaded; $0.volumes = [db] }
}

/// m3-rev-3-01, r4-01: the machine stops under the open Volumes page: the stream ends and the list is read again; Docker's refusal is not an
/// error (no "Cannot reach Docker" before the stopped state): the list stays until the engine state says stopped. Only a refusal that lasts
/// `quietAfterStop` while the engine still reads as running is an error.
@MainActor @Test func volumes_S22_machineStopsUnderTheOpenPage() async {
    let clock = TestClock()
    let now = LockIsolated(epoch)
    let unreachable = DeskError(.dockerUnreachable, "Cannot reach Docker at /tmp/docker.sock")
    var client = VolumesClient()
    client.list = { _ in throw unreachable }
    var containers = ContainersClient()
    containers.events = { _ in AsyncThrowingStream { $0.finish() } }
    var state = loaded([db, scratch])
    state.$selectedMachine.withLock { $0 = "default" }
    state.$engine.withLock { $0 = .running(machine: "default") }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient = client
        $0.containersClient = containers
        $0.continuousClock = clock
        $0.date = DateGenerator { now.value }
    }
    await s.send(.eventsStarted)
    await s.receive(\.eventsReloadDue)
    await s.receive(\.loadFailed) { $0.unreachableSince = epoch }
    #expect(s.state.status == .loaded && s.state.volumes.count == 2)
    await s.send(.eventsStopped)
    s.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    await s.send(.engineChanged)
    s.state.$engine.withLock { $0 = .running(machine: "default") }
    now.setValue(epoch + 11)
    await s.send(.retryTapped) { $0.status = .loading }
    await s.receive(\.loadFailed) { $0.status = .failed(unreachable); $0.unreachableSince = nil }
}

/// Start in place, and the New Volume sheet's words (OrbStack's shape: message under the title, the name in a card).
@MainActor @Test func volumes_S24_startInPlaceAndNewVolumeWords() async {
    let started = LockIsolated<[String]>([])
    var state = VolumesFeature.State(machine: "default")
    state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
    }
    await s.send(.engineOff(.start))
    await s.finish()
    #expect(started.value == ["default"])
    #expect(NewVolumeSheet.message(machine: "default") == "A volume keeps container data inside the machine default, apart from any container, so it survives when the container is deleted.")
    #expect(VolumesView.rowLine(db) == PlainSize.disk(412_000_000))
    #expect(VolumesView.rowLine(Volume(name: "x", created: epoch)) == "Size unknown")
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

/// T12 (EV-01): between Colima saying running and Docker answering, the page keeps the starting state and asks again every second; the
/// first list ends the wait (never blank).
@MainActor @Test func volumes_S25_dockerGapKeepsTheStartingState() async {
    let clock = TestClock()
    let answers = LockIsolated(0)
    var state = VolumesFeature.State(machine: "default")
    state.$selectedMachine.withLock { $0 = "default" }
    var op = DeskOperation(kind: .start, machine: "default", state: .running, started: epoch)
    op.steps = [OperationStep(step: .docker, status: .running, started: epoch)]
    state.$engine.withLock { $0 = .starting(machine: "default", progress: OperationProgress(op, now: epoch + 8)) }
    var client = VolumesClient()
    client.list = { _ in
        answers.withValue { $0 += 1 }
        if answers.value < 2 { throw DeskError(.dockerUnreachable, "Cannot reach Docker") }
        return [db]
    }
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient = client
        $0.continuousClock = clock
        $0.date = DateGenerator { epoch + 8 }
    }
    await s.send(.engineChanged) { $0.startSeen = DockerWait(machine: "default", since: epoch) }
    s.state.$engine.withLock { $0 = .running(machine: "default") }
    await s.send(.engineChanged) {
        $0.startSeen = nil
        $0.dockerWait = DockerWait(machine: "default", since: epoch)
        $0.status = .loading
    }
    await s.receive(\.loadFailed) { $0.status = .idle; $0.dockerWait?.firstRefusal = epoch + 8 }
    await clock.advance(by: .seconds(1))
    await s.receive(\.dockerWaitRetryDue)
    await s.receive(\.loaded) { $0.dockerWait = nil; $0.volumes = [db]; $0.status = .loaded }
}

/// Parity V5: the Sort menu orders the rows by name (A to Z first), size or created (biggest / newest first); the same field again turns
/// the direction round. The In Use and Unused sections keep the order.
@MainActor @Test func volumes_S26_sortMenu() async {
    let old = Volume(name: "b-old", created: epoch - 100, sizeBytes: 9)
    let s = store(loaded([db, scratch, cache, old]))
    #expect(s.state.visible.map(\.name) == ["b-old", "cache", "scratch", "shop_db-data"])
    await s.send(.sortTapped(.size)) { $0.sort = .size; $0.ascending = false }
    #expect(s.state.visible.map(\.name) == ["shop_db-data", "scratch", "cache", "b-old"])
    await s.send(.sortTapped(.size)) { $0.ascending = true }
    #expect(s.state.visible.map(\.name) == ["b-old", "cache", "scratch", "shop_db-data"])
    await s.send(.sortTapped(.created)) { $0.sort = .created; $0.ascending = false }
    #expect(s.state.visible.last?.name == "b-old")
    await s.send(.sortTapped(.name)) { $0.sort = .name; $0.ascending = true }
    await s.send(.queryChanged("s")) { $0.query = "s" }
    #expect(s.state.visible.map(\.name) == ["scratch", "shop_db-data"])
    #expect(VolumeSort.allCases.map(\.title) == ["Name", "Size", "Created"])
}

/// Parity V2: Import from File… on the New Volume sheet asks for a .tar, makes the volume with its files (the bytes sent so far under the
/// name), closes the sheet and selects the volume with a toast; a bad archive says so in the sheet in plain words and the sheet stays.
@MainActor @Test func volumes_S27_importFromFile() async {
    let file = URL(fileURLWithPath: "/tmp/notes-volume.tar")
    var client = VolumesClient()
    client.importArchive = { machine, name, url in
        #expect(machine == "default" && name == "notes" && url == file)
        return AsyncThrowingStream { c in
            c.yield(UploadProgress(sentBytes: 5_000, totalBytes: 10_240))
            c.yield(UploadProgress(sentBytes: 10_240, totalBytes: 10_240, made: ["notes"]))
            c.finish()
        }
    }
    var state = loaded([db])
    state.create = NewVolumeFeature.State(machine: "default", existing: ["shop_db-data"], name: "notes")
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
        $0.volumesClient = client
        $0.importFileClient.choose = { title, extensions in #expect(title == "Import from File" && extensions == ["tar"]); return file }
        $0.continuousClock = ImmediateClock()
        $0.date = DateGenerator { epoch }
    }
    s.exhaustivity = .off(showSkippedAssertions: false)
    await s.send(.create(.presented(.importTapped)))
    await s.receive(\.create.presented.importFileChosen) { $0.create?.importFile = file; $0.create?.isCreating = true }
    await s.receive(\.create.presented.importProgressed) { $0.create?.importProgress = UploadProgress(sentBytes: 5_000, totalBytes: 10_240) }
    #expect(s.state.create?.importLine == "Importing notes-volume.tar… \(PlainSize.disk(5_000)) of \(PlainSize.disk(10_240))")
    await s.receive(\.create.presented.importProgressed)
    await s.receive(\.create.presented.delegate.imported) {
        $0.create = nil
        $0.volumes = [Volume(name: "notes", created: epoch, sizeBytes: 10_240), db]
        $0.selection = "notes"
        $0.toast = "Imported notes-volume.tar into notes"
    }
}

@MainActor @Test func volumes_S28_importFailureStaysInTheSheet() async {
    let s = TestStore(initialState: NewVolumeFeature.State(machine: "default")) { NewVolumeFeature() } withDependencies: {
        $0.volumesClient.importArchive = { _, _, _ in
            AsyncThrowingStream { $0.finish(throwing: DeskError(.invalidInput, "Docker could not unpack this file: unexpected EOF", recovery: "Choose a .tar archive")) }
        }
    }
    let file = URL(fileURLWithPath: "/tmp/photo.png")
    await s.send(.importFileChosen(file)) { $0.importFile = file; $0.isCreating = true }
    await s.receive(\.createFailed) { $0.isCreating = false; $0.failure = "Docker could not unpack this file: unexpected EOF. Choose a .tar archive." }
    #expect(s.state.importLine == nil && s.state.canCreate)
    await s.send(.importFileChosen(nil))
}

/// Parity V4: the volume detail has Info and Files; Files opens the shared Files browser at /volume on a helper container that mounts the
/// volume, and leaving the tab, the row or the page removes the helper; a helper that arrives after the tab closed goes at once.
@MainActor @Test func volumes_S29_filesTabOnAHelperContainer() async {
    let closed = LockIsolated<[String]>([])
    var client = VolumesClient()
    client.openHelper = { machine, volume in #expect(machine == "default" && volume == "scratch"); return "helper1" }
    client.closeHelper = { _, id in closed.withValue { $0.append(id) } }
    var state = loaded([db, scratch], selection: "scratch")
    state.machine = "default"
    let s = TestStore(initialState: state) { VolumesFeature() } withDependencies: { $0.volumesClient = client }
    await s.send(.detailTabSelected(.files)) { $0.detailTab = .files }
    await s.receive(\.helperOpened) {
        $0.helper = "helper1"
        $0.files = FilesFeature.State(machine: "default", containerID: "helper1", name: "scratch", path: "/volume", root: "/volume")
    }
    await s.send(.detailTabSelected(.info)) { $0.detailTab = .info; $0.files = nil; $0.helper = nil }
    await s.finish()
    #expect(closed.value == ["helper1"])
    await s.send(.helperOpened(volume: "scratch", id: "late"))
    await s.finish()
    #expect(closed.value == ["helper1", "late"])
    #expect(VolumesFeature.DetailTab.allCases.map(\.title) == ["Info", "Files"])
}
