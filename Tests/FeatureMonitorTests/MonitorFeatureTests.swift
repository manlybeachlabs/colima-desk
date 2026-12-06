import CastleDesign
import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import FeatureMonitor

private let running = Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30)
private let stopped = Machine(name: "work", status: .stopped, cpus: 2, memoryBytes: 4 << 30)
private let t0 = Date(timeIntervalSince1970: 1_000)

private func sample(_ id: String, at seconds: Double = 0, cpu: Double = 1, mem: Int64 = 100 << 20, rx: Int64 = 0, tx: Int64 = 0, read: Int64 = 0, write: Int64 = 0) -> ContainerStats {
    ContainerStats(containerID: id, time: t0.addingTimeInterval(seconds), cpuPercent: cpu, memoryBytes: mem, memoryLimitBytes: 8 << 30, networkRxBytes: rx, networkTxBytes: tx, blockReadBytes: read, blockWriteBytes: write)
}

private func loaded(_ names: [(String, Double)] = [("aaa", 5), ("bbb", 20), ("ccc", 10)]) -> MonitorFeature.State {
    var state = MonitorFeature.State()
    state.phase = .loaded
    var row = MonitorMachineRow(machine: running, figures: MonitorFigures(cpu: 30, memoryBytes: 2 << 30, memoryLimitBytes: 8 << 30))
    row.containers = names.map { MonitorContainerRow(id: $0.0, name: "name-\($0.0)", figures: MonitorFigures(cpu: $0.1, memoryBytes: Int64($0.1) << 20)) }
    state.machines = [row, MonitorMachineRow(machine: stopped)]
    return state
}

@MainActor
private func store(_ state: MonitorFeature.State = MonitorFeature.State(), configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MonitorFeature> {
    let store = TestStore(initialState: state) { MonitorFeature() } withDependencies: {
        $0.statsClient.machine = { _ in .finished() }
        $0.statsClient.all = { _ in .finished() }
        $0.continuousClock = TestClock()
        configure(&$0)
    }
    store.exhaustivity = .off
    return store
}

@MainActor
@Test func CASE_MONITOR_1_loadsAndShowsTable() async {
    let store = store { $0.machinesClient.list = { [running, stopped] } }
    await store.send(.onAppear) { $0.phase = .loading }
    await store.receive(\.machinesLoaded) {
        $0.phase = .loaded
        $0.machines = [MonitorMachineRow(machine: running), MonitorMachineRow(machine: stopped)]
    }
    #expect(store.state.rows.map(\.id) == ["default", "work"])
    await store.send(.onDisappear)
}

@MainActor
@Test func CASE_MONITOR_2_machineFigures() async {
    let store = store(loaded()) {
        $0.machinesClient.list = { [running, stopped] }
    }
    await store.send(.usageSampled(machine: "default", VMUsage(cpuPercent: 42, memoryUsedBytes: 3 << 30, memoryTotalBytes: 8 << 30)))
    let row = store.state.machines[0]
    #expect(row.figures?.cpu == 42)
    #expect(row.figures?.memoryBytes == 3 << 30)
    #expect(row.figures?.memoryLimitBytes == 8 << 30)
    #expect(store.state.machines[1].figures == nil)
    #expect(MonitorFormat.cpu(42) == "42%")
    // A refresh keeps the stopped machine without figures and drops those of a machine that stopped.
    await store.send(.machinesLoaded([running.with(status: .stopped), stopped]))
    #expect(store.state.machines.allSatisfy { $0.figures == nil && $0.containers.isEmpty })
}

@MainActor
@Test func CASE_MONITOR_3_containerRows() async {
    var state = loaded()
    state.machines[0].containers = []
    let named = Container(id: "aaa", name: "web", image: "nginx", state: .running, status: "Up", created: t0)
    let store = store(state) { $0.containersClient.list = { _ in [named] } }
    await store.send(.statsSampled(machine: "default", [sample("aaa"), sample("zzzzzzzzzzzzzzzz")]))
    await store.receive(\.containersLoaded)
    let names = store.state.machines[0].containers.map(\.name)
    #expect(names == ["web", "zzzzzzzzzzzz"])
    // The stopped machine has no container rows.
    #expect(store.state.machines[1].containers.isEmpty)
    // A container missing from the next sample is gone.
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 1)]))
    #expect(store.state.machines[0].containers.map(\.id) == ["aaa"])
}

@MainActor
@Test func CASE_MONITOR_4_samplesKeepSelection() async {
    var state = loaded()
    state.machines[0].containers = []
    state.names = ["aaa": "web", "bbb": "db"]
    let store = store(state)
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 0, rx: 1_000, tx: 0, read: 0), sample("bbb")]))
    let selection = MonitorRowID.container(machine: "default", id: "aaa")
    await store.send(.rowSelected(selection)) { $0.selection = selection }
    await store.send(.headerTapped(.name)) { $0.sort = MonitorSort(column: .name, ascending: true) }
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 2, cpu: 9, rx: 5_000, tx: 1_000, read: 4_000), sample("bbb", at: 2)]))
    let web = store.state.machines[0].containers[0]
    #expect(web.figures.cpu == 9)
    #expect(web.figures.networkBytesPerSecond == 2_500)
    #expect(web.figures.diskBytesPerSecond == 2_000)
    #expect(store.state.selection == selection)
    #expect(store.state.sort == MonitorSort(column: .name, ascending: true))
    #expect(store.state.samples == 2)
}

@MainActor
@Test func CASE_MONITOR_5_sortCycle() async {
    let store = store(loaded())
    await store.send(.headerTapped(.cpu)) { $0.sort = MonitorSort(column: .cpu, ascending: false) }
    #expect(store.state.rows.first { $0.id == "default" }!.containers.map(\.id) == ["bbb", "ccc", "aaa"])
    #expect(store.state.rows.map(\.id) == ["default", "work"])
    await store.send(.headerTapped(.cpu)) { $0.sort = MonitorSort(column: .cpu, ascending: true) }
    #expect(store.state.rows.first { $0.id == "default" }!.containers.map(\.id) == ["aaa", "ccc", "bbb"])
    await store.send(.headerTapped(.cpu)) { $0.sort = nil }
    #expect(store.state.rows.first { $0.id == "default" }!.containers.map(\.id) == ["aaa", "bbb", "ccc"])
    await store.send(.headerTapped(.name)) { $0.sort = MonitorSort(column: .name, ascending: true) }
    await store.send(.headerTapped(.name)) { $0.sort = MonitorSort(column: .name, ascending: false) }
    #expect(store.state.rows.first { $0.id == "default" }!.containers.map(\.id) == ["ccc", "bbb", "aaa"])
    await store.send(.headerTapped(.memory)) { $0.sort = MonitorSort(column: .memory, ascending: false) }
    #expect(store.state.rows.first { $0.id == "default" }!.containers.first?.id == "bbb")
    // A stopped machine (no figures) sorts below a running one when the biggest is first.
    await store.send(.headerTapped(.cpu)) { $0.sort = MonitorSort(column: .cpu, ascending: false) }
    #expect(store.state.rows.map(\.id) == ["default", "work"])
}

@MainActor
@Test func CASE_MONITOR_6_fold() async {
    var state = loaded()
    state.selection = MonitorRowID.container(machine: "default", id: "bbb")
    let store = store(state)
    await store.send(.foldToggled("default")) {
        $0.folded = ["default"]
        $0.selection = MonitorRowID.machine("default")
    }
    await store.send(.foldToggled("default")) { $0.folded = [] }
}

@MainActor
@Test func CASE_MONITOR_7_totals() async {
    var state = loaded()
    state.machines[0].containers[0].figures.networkBytesPerSecond = 1_000
    state.machines[0].containers[1].figures.networkBytesPerSecond = 2_000
    state.machines[0].containers[2].figures.diskBytesPerSecond = 500
    let totals = state.totals
    #expect(totals.machines == 1)
    #expect(totals.containers == 3)
    #expect(totals.cpu == 30)
    #expect(totals.memoryBytes == 2 << 30)
    #expect(totals.memoryLimitBytes == 8 << 30)
    #expect(totals.networkBytesPerSecond == 3_000)
    #expect(totals.diskBytesPerSecond == 500)
    #expect(MonitorFeature.State().totals == MonitorTotals())
}

@MainActor
@Test func CASE_MONITOR_8_openJumps() async {
    let requests = LockIsolated<[NavigationRequest]>([])
    var state = loaded()
    let store = store(state) { $0.navigator.open = { request in requests.withValue { $0.append(request) } } }
    await store.send(.openTapped)
    #expect(requests.value.isEmpty)
    let id = MonitorRowID.container(machine: "default", id: "bbb")
    await store.send(.rowSelected(id)) { $0.selection = id }
    await store.send(.openTapped)
    await store.finish()
    #expect(requests.value == [NavigationRequest(page: .containers, selection: "bbb", machine: "default")])
    state = store.state
    await store.send(.rowSelected(MonitorRowID.machine("work"))) { $0.selection = MonitorRowID.machine("work") }
    await store.send(.openTapped)
    await store.finish()
    #expect(requests.value.last == NavigationRequest(page: .machines, selection: "work"))
}

@MainActor
@Test func CASE_MONITOR_9_pauseResume() async {
    let store = store(loaded()) { $0.machinesClient.list = { [running, stopped] } }
    await store.send(.pauseToggled) { $0.paused = true }
    await store.send(.usageSampled(machine: "default", VMUsage(cpuPercent: 99)))
    #expect(store.state.machines[0].figures?.cpu == 30)
    #expect(store.state.samples == 0)
    await store.send(.pauseToggled) { $0.paused = false }
    await store.receive(\.machinesLoaded)
    await store.send(.usageSampled(machine: "default", VMUsage(cpuPercent: 99)))
    #expect(store.state.machines[0].figures?.cpu == 99)
    await store.send(.onDisappear)
}

@MainActor
@Test func CASE_MONITOR_10_emptyStates() async {
    let store = store(MonitorFeature.State()) { $0.machinesClient.list = { [] } }
    await store.send(.onAppear)
    await store.receive(\.machinesLoaded) { $0.phase = .loaded }
    #expect(store.state.machines.isEmpty)
    await store.send(.machinesLoaded([running.with(status: .stopped), stopped]))
    #expect(store.state.runningCount == 0)
    #expect(store.state.rows.count == 2)
    #expect(store.state.totals.machines == 0)
}

@MainActor
@Test func CASE_MONITOR_11_errorRetry() async {
    let fail = LockIsolated(true)
    let store = store { $0.machinesClient.list = { if fail.value { throw DeskError(.commandFailed, "No answer") } else { [running] } } }
    await store.send(.onAppear) { $0.phase = .loading }
    await store.receive(\.loadFailed) { $0.phase = .failed(DeskError(.commandFailed, "No answer")) }
    fail.setValue(false)
    await store.send(.retryTapped) { $0.phase = .loading }
    await store.receive(\.machinesLoaded) { $0.phase = .loaded }
    #expect(store.state.machines.count == 1)
    await store.send(.onDisappear)
}

@MainActor
@Test func CASE_MONITOR_12_longNamesManyRows() async {
    var state = loaded([])
    let long = String(repeating: "very-long-name-", count: 12)
    state.machines[0].containers = (1...200).map { MonitorContainerRow(id: "id\($0)", name: $0 == 7 ? long : "service-\($0)", figures: MonitorFigures(cpu: Double($0 % 13))) }
    let store = store(state)
    #expect(store.state.rows.first { $0.id == "default" }!.containers.count == 200)
    // Names sort the way a person counts: 2 before 10.
    await store.send(.headerTapped(.name)) { $0.sort = MonitorSort(column: .name, ascending: true) }
    let names = store.state.rows.first { $0.id == "default" }!.containers.map(\.name)
    #expect(names.firstIndex(of: "service-2")! < names.firstIndex(of: "service-10")!)
    #expect(names.contains(long))
    #expect(store.state.totals.containers == 200)
    // A selected row that goes away clears the selection.
    await store.send(.rowSelected(MonitorRowID.container(machine: "default", id: "id7")))
    await store.send(.statsSampled(machine: "default", []))
    #expect(store.state.selection == nil)
}

@Test func CASE_MONITOR_13_menuCommands() {
    let commands = MonitorCommands.commands
    #expect(Set(commands.map(\.id)).count == commands.count)
    #expect(commands.map(\.id) == ["monitor.pause", "monitor.refresh", "monitor.open"])
    #expect(commands.allSatisfy { $0.key != nil && $0.modifiers == ["command", "option"] })
    #expect(MonitorSurfaces.surfaces.allSatisfy { $0.id.hasPrefix("monitor.") })
}

@MainActor
@Test func CASE_MONITOR_20_endedStreamAndMachineChangesShow() async {
    // A stream that dies: the row goes to dashes and the list is read again (the machine was stopped from the menu bar).
    var state = loaded()
    state.watching = ["default"]
    let ended = store(state) { $0.machinesClient.list = { [running.with(status: .stopped), stopped] } }
    await ended.send(.streamEnded(machine: "default"))
    #expect(ended.state.machines[0].figures == nil && ended.state.machines[0].containers.isEmpty)
    await ended.receive(\.machinesLoaded)
    #expect(ended.state.machines[0].machine.status == .stopped)
    await ended.send(.onDisappear)

    // A machine started elsewhere shows up (and is watched) without any press: the list is read again every few seconds.
    let clock = TestClock()
    let second = Machine(name: "work", status: .running, cpus: 2, memoryBytes: 4 << 30)
    let polled = store(loaded()) {
        $0.continuousClock = clock
        $0.statsClient.machine = { _ in AsyncThrowingStream { _ in } }
        $0.statsClient.all = { _ in AsyncThrowingStream { _ in } }
        $0.machinesClient.list = { [running, second] }
    }
    await polled.send(.onAppear)
    await polled.receive(\.machinesLoaded)
    await clock.advance(by: .seconds(10))
    await polled.receive(\.pollTick)
    await polled.receive(\.machinesLoaded)
    #expect(polled.state.machines.map(\.machine.status) == [.running, .running])
    #expect(polled.state.watching == ["default", "work"])
    await polled.send(.onDisappear)
}

@MainActor
@Test func CASE_MONITOR_21_unknownNamesAreAskedAgain() async {
    var state = loaded()
    state.machines[0].containers = []
    let asks = LockIsolated(0)
    let named = Container(id: "aaa", name: "web", image: "nginx", state: .running, status: "Up", created: t0)
    let store = store(state) {
        $0.containersClient.list = { _ in
            asks.withValue { $0 += 1 }
            if asks.value == 1 { throw DeskError(.commandFailed, "not now") }
            return [named]
        }
    }
    await store.send(.statsSampled(machine: "default", [sample("aaa")]))
    await store.receive(\.containersLoaded)
    #expect(store.state.machines[0].containers.map(\.name) == ["aaa"])
    // Within a few samples it does not ask again; after them it does, and the name arrives.
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 1)]))
    #expect(asks.value == 1)
    for second in 3...5 { await store.send(.statsSampled(machine: "default", [sample("aaa", at: Double(second))])) }
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 6)]))
    await store.receive(\.containersLoaded)
    #expect(asks.value == 2)
    #expect(store.state.machines[0].containers.map(\.name) == ["web"])
}

@MainActor
@Test func CASE_MONITOR_22_rowsMoveWithArrowsAndOpenWithReturn() async {
    let opened = LockIsolated<[NavigationRequest]>([])
    let store = store(loaded()) { $0.navigator = NavigatorClient(open: { request in opened.withValue { $0.append(request) } }, requests: { .finished }) }
    await store.send(.moveSelection(1))
    #expect(store.state.selection == MonitorRowID.machine("default"))
    await store.send(.moveSelection(1))
    #expect(store.state.selection == MonitorRowID.container(machine: "default", id: "aaa"))
    await store.send(.moveSelection(-1))
    #expect(store.state.selection == MonitorRowID.machine("default"))
    await store.send(.moveSelection(-1))
    #expect(store.state.selection == MonitorRowID.machine("default"), "the first row stays")
    await store.send(.moveSelection(1))
    await store.send(.openTapped)
    await store.finish()
    #expect(opened.value == [NavigationRequest(page: .containers, selection: "aaa", machine: "default")])
}

/// T12, T1: with nothing running and the picked machine's engine known to be off, the page shows the one engine-off state (no empty table,
/// no "Nothing is running"); no machine at all offers Create Default Machine; a machine running elsewhere keeps the table. Start starts in place.
@MainActor @Test func CASE_MONITOR_26_engineOffWhenNothingRuns() async {
    var state = MonitorFixtures.allStopped()
    state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    #expect(state.showsEngineOff)
    #expect(state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
    state.$engine.withLock { $0 = .noMachine }
    #expect(MonitorFixtures.empty().showsEngineOff)
    state.$engine.withLock { $0 = .unknown }
    #expect(!state.showsEngineOff)
    var busy = MonitorFixtures.busy()
    busy.$engine.withLock { $0 = .stopped(machine: "work", otherRunning: "default") }
    #expect(!busy.showsEngineOff)
    let started = LockIsolated<[String]>([])
    var off = MonitorFixtures.allStopped()
    off.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
    let s = TestStore(initialState: off) { MonitorFeature() } withDependencies: {
        $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
    }
    await s.send(.engineOff(.start))
    await s.finish()
    #expect(started.value == ["default"])
}

// MARK: Update Frequency and Stop (parity A1)

@MainActor
@Test func CASE_MONITOR_27_updateFrequencyShowsOneSamplePerPeriod() async {
    let clock = LockIsolated(t0)
    let store = store(loaded()) { $0.date = DateGenerator { clock.value }; $0.containersClient.list = { _ in [] } }
    #expect(store.state.frequency == .everySecond)
    let usage = { (cpu: Double) in VMUsage(cpuPercent: cpu, memoryUsedBytes: 1 << 30, memoryTotalBytes: 8 << 30) }
    await store.send(.frequencyChosen(.everyFiveSeconds)) { $0.frequency = .everyFiveSeconds }
    await store.send(.usageSampled(machine: "default", usage(10)))
    #expect(store.state.machines[0].figures?.cpu == 10)
    // One and four seconds later: not shown; five seconds after the shown one: shown.
    clock.setValue(t0 + 1)
    await store.send(.usageSampled(machine: "default", usage(20)))
    clock.setValue(t0 + 4)
    await store.send(.usageSampled(machine: "default", usage(30)))
    #expect(store.state.machines[0].figures?.cpu == 10)
    clock.setValue(t0 + 5)
    await store.send(.usageSampled(machine: "default", usage(40)))
    #expect(store.state.machines[0].figures?.cpu == 40)
    // Container samples follow the same period, per machine.
    clock.setValue(t0 + 6)
    await store.send(.statsSampled(machine: "default", [sample("aaa", cpu: 7)]))
    clock.setValue(t0 + 7)
    await store.send(.statsSampled(machine: "default", [sample("aaa", at: 1, cpu: 8)]))
    #expect(store.state.machines[0].containers.map(\.figures.cpu) == [7])
    // Back to every second: every sample shows.
    await store.send(.frequencyChosen(.everySecond)) { $0.frequency = .everySecond }
    await store.send(.usageSampled(machine: "default", usage(50)))
    #expect(store.state.machines[0].figures?.cpu == 50)
    #expect(MonitorFrequency.allCases.map(\.title) == ["Every Second", "Every 2 Seconds", "Every 5 Seconds"])
    #expect(MonitorFrequency.everyTwoSeconds.shows(elapsed: 1.8))
    #expect(!MonitorFrequency.everyTwoSeconds.shows(elapsed: 1.0))
}

@MainActor
@Test func CASE_MONITOR_28_stopAsksThenStopsTheSelectedRow() async {
    let stoppedMachines = LockIsolated<[String]>([])
    let stoppedContainers = LockIsolated<[String]>([])
    let store = store(loaded()) {
        $0.machinesClient.list = { [running, stopped] }
        $0.machinesClient.stop = { name in stoppedMachines.withValue { $0.append(name) } }
        $0.containersClient.stop = { machine, id in stoppedContainers.withValue { $0.append("\(machine)/\(id)") } }
    }
    // Nothing selected, or a stopped machine: nothing to stop.
    #expect(store.state.stopTarget == nil)
    await store.send(.rowSelected(MonitorRowID.machine("work"))) { $0.selection = "m:work" }
    #expect(store.state.stopTarget == nil)
    await store.send(.stopTapped)
    #expect(store.state.pendingStop == nil)
    // A container: asks, Cancel stops nothing.
    let row = MonitorRowID.container(machine: "default", id: "bbb")
    await store.send(.rowSelected(row)) { $0.selection = row }
    await store.send(.stopTapped) { $0.pendingStop = .container(machine: "default", id: "bbb", name: "name-bbb") }
    #expect(MonitorWords.stopTitle(store.state.pendingStop) == "Stop name-bbb?")
    await store.send(.stopCancelled) { $0.pendingStop = nil }
    #expect(stoppedContainers.value.isEmpty)
    // Asks again, Stop stops it through the client and says so.
    await store.send(.stopTapped)
    await store.send(.stopConfirmed)
    await store.receive(\.stopFinished)
    #expect(stoppedContainers.value == ["default/bbb"])
    #expect(store.state.toast == "Stopped name-bbb")
    // The running machine: its own question, then the machine stops.
    await store.send(.rowSelected(MonitorRowID.machine("default")))
    await store.send(.stopTapped) { $0.pendingStop = .machine("default") }
    #expect(MonitorWords.stopMessage(store.state.pendingStop).hasPrefix("Its containers stop too"))
    await store.send(.stopConfirmed)
    await store.receive(\.stopFinished)
    #expect(stoppedMachines.value == ["default"])
    await store.skipInFlightEffects()
}

@MainActor
@Test func CASE_MONITOR_29_stopThatFailsSaysWhy() async {
    let store = store(loaded()) {
        $0.machinesClient.list = { [running, stopped] }
        $0.machinesClient.stop = { _ in throw DeskError(.commandFailed, "colima stop timed out") }
    }
    await store.send(.rowSelected(MonitorRowID.machine("default")))
    await store.send(.stopTapped)
    await store.send(.stopConfirmed) { $0.pendingStop = nil; $0.stopping = .machine("default") }
    await store.receive(\.stopFinished) { $0.stopping = nil }
    #expect(store.state.toast == "Couldn't stop default: colima stop timed out")
    await store.skipInFlightEffects()
}
