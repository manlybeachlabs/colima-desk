import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

@MainActor
struct MachinesListTests {
    @Test func CASE_MCH_01_S01_loadingState() async {
        let initial = MachinesFeature.State()
        #expect(initial.load == .loading)
        #expect(initial.machines.isEmpty)
        #expect(initial.subtitle == "Loading")
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        #expect(store.state.load == .loaded)
        await store.finish()
    }

    @Test func CASE_MCH_02_S02_rowsShowFacts() async {
        let state = MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, dockerContextMachine: "default", selected: "default")
        let running = state.rowFacts(MachinesSamples.defaultMachine)
        #expect(running.word == "Running" && running.shape == .dot)
        #expect(running.dockerContext && !running.kubernetes)
        #expect(running.line == "Docker · aarch64 · 4 CPU · 8 GB · 100 GB")
        let cluster = state.rowFacts(MachinesSamples.cluster)
        #expect(cluster.kubernetes && !cluster.dockerContext)
        let stopped = state.rowFacts(MachinesSamples.work)
        #expect(stopped.word == "Stopped" && stopped.shape == .ring)
        #expect(stopped.line.hasPrefix("Containerd"))
        #expect(state.rowFacts(MachinesSamples.starting).word == "Starting…")
        #expect(state.rowFacts(MachinesSamples.broken).word == "Error" && state.rowFacts(MachinesSamples.broken).warns)
        #expect(state.subtitle == "5 machines · 2 running")
        #expect(MachinesFeature.machineName(forContext: "colima", in: MachinesSamples.mixed) == "default")
        #expect(MachinesFeature.machineName(forContext: "colima-work", in: MachinesSamples.mixed) == "work")
        #expect(MachinesFeature.machineName(forContext: "desktop-linux", in: MachinesSamples.mixed) == nil)
    }

    @Test func CASE_MCH_03_S03_emptyList() async {
        let store = pageStore(.empty)
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        #expect(store.state.load == .loaded)
        #expect(store.state.machines.isEmpty)
        #expect(store.state.detail == nil)
        #expect(store.state.subtitle == "No machines")
        await store.finish()
    }

    @Test func CASE_MCH_04_S04_notInstalled() async {
        let store = pageStore(.noColima)
        await store.send(.onAppear)
        await store.receive(\.listFailed)
        #expect(store.state.load == .notInstalled)
        await store.finish()
    }

    @Test func CASE_MCH_05_S05_errorAndRetry() async {
        let store = pageStore(.error)
        await store.send(.onAppear)
        await store.receive(\.listFailed)
        guard case .failed = store.state.load else { Issue.record("expected failed, got \(store.state.load)"); return }
        await store.send(.retry) { $0.load = .loading }
        await store.receive(\.listFailed)
        guard case .failed = store.state.load else { Issue.record("expected failed again"); return }
        await store.finish()
    }

    @Test func CASE_MCH_06_S06_selectShowsDetail() async {
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        #expect(store.state.selectedMachine == "default")
        await store.send(.select("work"))
        #expect(store.state.selectedMachine == "work")
        #expect(store.state.detail?.machine.name == "work")
        #expect(store.state.detail?.tab == .info)
        await store.send(.select(nil))
        #expect(store.state.detail == nil)
        await store.finish()
    }

    @Test func CASE_MCH_07_S07_startShowsProgress() async {
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.start, "work"))
        #expect(store.state.busy == ["work"])
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(store.state.busy.isEmpty)
        let op = DeskOperation(kind: .start, machine: "work", progress: ["INFO[0001] provisioning ..."], fraction: 0.4, state: .running)
        var machine = MachinesSamples.work
        machine.status = .starting
        let state = MachinesFeature.State(load: .loaded, machines: [machine], operations: ["work": op])
        let facts = state.rowFacts(machine)
        #expect(facts.word == "Starting…" && facts.isBusy && facts.line == "provisioning ..." && facts.fraction == 0.4)
        await store.finish()
    }

    @Test func CASE_MCH_08_S08_stop() async {
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.stop, "default"))
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(store.state.machine("default")?.status == .stopped)
        await store.finish()
    }

    @Test func CASE_MCH_08_S08_startQueuedBehindStop() async {
        // The fake world's stop, slowed so the Start lands while it still runs.
        let store = pageStore {
            let world = $0.machinesClient
            $0.machinesClient.stop = { name in try await Task.sleep(for: .milliseconds(300)); try await world.stop(name) }
        }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.stop, "default"))
        #expect(store.state.canQueueStart("default"))
        // Start while the stop runs is kept, not dropped, and runs when the stop ends.
        await store.send(.lifecycle(.start, "default")) { $0.queued["default"] = .start }
        #expect(store.state.canQueueStart("default") == false)
        await store.receive(\.lifecycleFinished) { $0.queued = [:] }
        await store.receive(\.lifecycle)
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(store.state.machine("default")?.status == .running)
        #expect(store.state.busy.isEmpty && store.state.inFlight.isEmpty)
        await store.finish()
    }

    /// The kubernetes-machine-stops flake: the stop has ended in the page, but a late list read (taken while the stop ran) still says
    /// Stopping. Start pressed then must not be dropped (the button was disabled and the reducer had nothing to queue it behind): it is
    /// queued, and runs once, as soon as the list reads the machine stopped.
    @Test func CASE_MCH_08_S08_startWhileListedStoppingRunsOnce() async {
        let starts = LockIsolated(0)
        let stale = LockIsolated(false)
        let store = pageStore {
            let world = $0.machinesClient
            $0.machinesClient.start = { name in starts.withValue { $0 += 1 }; try await world.start(name) }
            // While `stale` is on, every read still says Stopping (the late read of the flake).
            $0.machinesClient.list = {
                var list = try await world.list()
                if stale.value, let i = list.firstIndex(where: { $0.name == "default" }) { list[i].status = .stopping }
                return list
            }
        }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.stop, "default"))
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        stale.setValue(true)
        await store.send(.watchTick)
        await store.receive(\.listLoaded)
        #expect(store.state.machine("default")?.status == .stopping)
        #expect(store.state.inFlight.isEmpty && store.state.canQueueStart("default"))
        await store.send(.lifecycle(.start, "default")) { $0.queued["default"] = .start }
        await store.receive(\.listLoaded)          // the re-read the press asks for: still Stopping, the Start stays queued
        #expect(store.state.queued["default"] == .start && starts.value == 0)
        // A second press while queued changes nothing (Start reaches the backend once).
        await store.send(.lifecycle(.start, "default"))
        stale.setValue(false)
        await store.send(.watchTick)
        await store.receive(\.listLoaded) { $0.queued = [:] }
        await store.receive(\.lifecycle)
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(starts.value == 1)
        #expect(store.state.machine("default")?.status == .running)
        #expect(store.state.busy.isEmpty && store.state.inFlight.isEmpty && store.state.queued.isEmpty)
        await store.finish()
    }

    /// Start pressed while a stop of the page runs AND the list already says Stopping: queued once, run once when the stop ends.
    @Test func CASE_MCH_08_S08_startDuringOwnStopListedStoppingRunsOnce() async {
        let starts = LockIsolated(0)
        let store = pageStore {
            let world = $0.machinesClient
            $0.machinesClient.stop = { name in try await Task.sleep(for: .milliseconds(300)); try await world.stop(name) }
            $0.machinesClient.start = { name in starts.withValue { $0 += 1 }; try await world.start(name) }
        }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.stop, "default"))
        var stopping = store.state.machines
        if let i = stopping.firstIndex(where: { $0.name == "default" }) { stopping[i].status = .stopping }
        await store.send(.listLoaded(machines: stopping, dockerContextMachine: nil))
        await store.send(.lifecycle(.start, "default")) { $0.queued["default"] = .start }
        await store.send(.lifecycle(.start, "default"))
        await store.receive(\.lifecycleFinished)
        await store.receive(\.lifecycle)
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(starts.value == 1)
        #expect(store.state.machine("default")?.status == .running && store.state.queued.isEmpty)
        await store.finish()
    }

    @Test func CASE_MCH_09_S09_restart() async {
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.restart, "default"))
        await store.receive(\.lifecycleFinished)
        await store.skipReceivedActions()
        #expect(store.state.machine("default")?.status == .running)
        await store.finish()
    }

    @Test func CASE_MCH_10_S10_deleteKeepsData() async {
        let deleted = LockIsolated<[String]>([])
        let store = pageStore { $0.machinesClient.delete = { name, withData in deleted.withValue { $0.append("\(name):\(withData)") } } }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.deleteTapped("work")) { $0.deleting = .init(name: "work", withData: false) }
        await store.send(.deleteConfirmed)
        await store.receive(\.deleteFinished)
        #expect(deleted.value == ["work:false"])
        #expect(store.state.toast == "Deleted work")
        await store.skipReceivedActions()
        await store.finish()
    }

    @Test func CASE_MCH_11_S11_deleteWithData() async {
        let deleted = LockIsolated<[String]>([])
        let store = pageStore { $0.machinesClient.delete = { name, withData in deleted.withValue { $0.append("\(name):\(withData)") } } }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.deleteTapped("work"))
        await store.send(.setDeleteWithData(true)) { $0.deleting?.withData = true }
        await store.send(.deleteConfirmed)
        await store.receive(\.deleteFinished)
        #expect(deleted.value == ["work:true"])
        await store.skipReceivedActions()
        await store.finish()
    }

    @Test func CASE_MCH_12_S12_cancelDelete() async {
        let store = pageStore()
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.deleteTapped("work"))
        await store.send(.deleteCancelled) { $0.deleting = nil }
        #expect(store.state.machine("work") != nil)
        await store.finish()
    }

    @Test func CASE_MCH_13_S13_failedAction() async {
        let store = pageStore { $0.machinesClient.stop = { _ in throw DeskError(.commandFailed, "the VM did not answer") } }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.stop, "default"))
        await store.receive(\.lifecycleFinished)
        #expect(store.state.rowErrors["default"] == "the VM did not answer. Check the machine’s Logs tab, then try again.")
        #expect(store.state.toast == "Stop of default failed: the VM did not answer. Check the machine’s Logs tab, then try again.")
        let facts = store.state.rowFacts(store.state.machine("default")!)
        #expect(facts.warns && facts.line == "the VM did not answer. Check the machine’s Logs tab, then try again.")
        await store.send(.dismissToast) { $0.toast = nil }
        await store.finish()
    }

    /// L-30: a failed start shows colima's message and a next step, not its raw logfmt line.
    @Test func CASE_MCH_25_S13_failedStartShowsMessageNotLogfmt() async {
        let raw = "time=\"2026-12-05T10:00:00+07:00\" level=fatal msg=\"error starting vm: error at 'starting': exit status 1\""
        let store = pageStore { $0.machinesClient.start = { _ in throw DeskError(.commandFailed, raw) } }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        await store.send(.lifecycle(.start, "work"))
        await store.receive(\.lifecycleFinished)
        let expected = "error starting vm: error at 'starting': exit status 1. Check the machine’s Logs tab, then try again."
        #expect(store.state.rowErrors["work"] == expected)
        #expect(store.state.toast == "Start of work failed: \(expected)")
        #expect(!(store.state.toast ?? "").contains("level="))
        await store.send(.dismissToast) { $0.toast = nil }
        await store.finish()
    }

    @Test func CASE_MCH_13_S13_forceStopAfterFailedStop() async {
        let forced = LockIsolated<[String]>([])
        let store = pageStore {
            $0.machinesClient.stop = { _ in throw DeskError(.commandFailed, "the VM did not answer") }
            $0.machinesClient.forceStop = { name in forced.withValue { $0.append(name) } }
        }
        await store.send(.onAppear)
        await store.receive(\.listLoaded)
        #expect(store.state.forceStopOffered.isEmpty)
        await store.send(.lifecycle(.stop, "default"))
        await store.receive(\.lifecycleFinished) { $0.forceStopOffered = ["default"] }
        // Force Stop is offered on the machine whose stop failed, and calls MachinesClient.forceStop.
        await store.send(.lifecycle(.forceStop, "default")) { $0.forceStopOffered = [] }
        await store.receive(\.lifecycleFinished)
        #expect(forced.value == ["default"])
        #expect(store.state.rowErrors["default"] == nil)
        await store.skipReceivedActions()
        await store.finish()
    }

    @Test func CASE_MCH_18_S18_sheetRequests() async {
        let store = pageStore()
        await store.send(.newMachineTapped)
        #expect(store.state.sheet?.mode == .create)
        await store.send(.sheet(.presented(.delegate(.cancelled))))
        #expect(store.state.sheet == nil)
        await store.send(.editTapped("work"))
        #expect(store.state.sheet?.mode == .edit("work"))
        await store.send(.sheet(.presented(.delegate(.saved(name: "work")))))
        #expect(store.state.sheet == nil && store.state.selectedMachine == "work" && store.state.toast == "Edited work")
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.delegate(.saved(name: "fresh")))))
        #expect(store.state.toast == "Created fresh")
        await store.skipReceivedActions()
        await store.finish()
    }

    @Test func CASE_MCH_19_S19_manyRowsAndJump() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let many = MachinesSamples.many(40)
        #expect(many.count == 40 && many.contains { $0.name.count > 60 })
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: many, selected: "default")) { $0.navigator.open = { request in opened.withValue { $0.append(request) } } }
        await store.send(.showContainers("default"))
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .containers, machine: "default")])
    }

    @Test func CASE_MCH_20_S20_operationsOnFakeWorld() async {
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, selected: "default"))
        let op = DeskOperation(kind: .start, machine: "staging", progress: ["INFO[0000] starting colima [profile=staging]"], fraction: 0.2, state: .running)
        await store.send(.operationsUpdated([op]))
        #expect(store.state.operations["staging"] == op)
        let facts = store.state.rowFacts(MachinesSamples.starting)
        #expect(facts.line == "starting colima [profile=staging]")
        #expect(MachineRowFacts.cleanProgress("INFO[0004] done") == "done")
        await store.skipReceivedActions()
        await store.finish()
    }

    /// Leaving the page ends the operations stream: an update after `.onDisappear` must not reload the list (exhaustive from there on).
    @Test func CASE_MCH_22_S20_leavingStopsUpdates() async {
        let (stream, continuation) = AsyncStream<[DeskOperation]>.makeStream()
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, selected: "default")) { $0.operationsClient.updates = { stream } }
        await store.send(.onAppear)
        await store.skipReceivedActions()
        await store.send(.onDisappear)
        await store.skipReceivedActions()
        store.exhaustivity = .on
        continuation.yield([DeskOperation(kind: .start, machine: "staging", progress: [], fraction: 0.1, state: .running)])
        await store.finish(timeout: .milliseconds(300))
    }

    /// A machine stopped outside the app: the open page re-reads the list on its own, keeps the list when a read fails, and stops when left.
    @Test func CASE_MCH_24_S03_watchFollowsOutsideChanges() async {
        let clock = TestClock()
        let current = LockIsolated<[Machine]>(MachinesSamples.mixed)
        let failing = LockIsolated(false)
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, selected: "default")) {
            $0.continuousClock = clock
            $0.machinesClient.list = { if failing.value { throw DeskError(.commandFailed, "colima list failed") }; return current.value }
        }
        await store.send(.startWatching)
        current.setValue(MachinesSamples.mixed.map { machine in
            var copy = machine
            if copy.name == "default" { copy.status = .stopped }
            return copy
        })
        await clock.advance(by: MachinesFeature.watchInterval)
        await store.receive(\.watchTick)
        await store.receive(\.listLoaded)
        #expect(store.state.machines.first { $0.name == "default" }?.status == .stopped)
        failing.setValue(true)
        await clock.advance(by: MachinesFeature.watchInterval)
        await store.receive(\.watchTick)
        #expect(store.state.load == .loaded && !store.state.machines.isEmpty)
        await store.send(.onDisappear)
        await store.skipReceivedActions()
        store.exhaustivity = .on
        await clock.advance(by: MachinesFeature.watchInterval * 2)
        await store.finish(timeout: .milliseconds(300))
    }

    /// Up and Down move the selection (a person without a mouse reaches every machine); the ends stop.
    @Test func CASE_MCH_23_S06_keyboardSelection() async {
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, selected: "default"))
        await store.send(.moveSelection(1))
        #expect(store.state.selectedMachine == "work")
        await store.send(.moveSelection(1))
        #expect(store.state.selectedMachine == "cluster")
        await store.send(.moveSelection(-1))
        await store.send(.moveSelection(-1))
        await store.send(.moveSelection(-1))
        #expect(store.state.selectedMachine == "default")
        await store.send(.moveSelection(99))
        #expect(store.state.selectedMachine == "legacy")
        await store.skipReceivedActions()
        await store.finish()
    }
}
