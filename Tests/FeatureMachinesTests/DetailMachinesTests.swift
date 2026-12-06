import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import DeskTerminal
import Testing
@testable import FeatureMachines

@MainActor
struct MachinesDetailTests {
    private func detailStore(_ machine: Machine, scenario: Scenario = .busy20, tab: MachineDetailFeature.Tab = .info) -> TestStoreOf<MachineDetailFeature> {
        let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(10))
        let store = TestStore(initialState: MachineDetailFeature.State(machine: machine, tab: tab)) { MachineDetailFeature() } withDependencies: {
            world.clients.install(into: &$0)
        }
        store.exhaustivity = .off
        return store
    }

    private var running: Machine { Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: "/tmp/colima-desk-fake/default/docker.sock", address: "192.168.106.2") }

    /// The Logs tab reads the machine's log files (Colima, Lima, boot console) and reads them again every 2 s while it shows; leaving the
    /// tab stops the reads (parity M2).
    @Test func CASE_MCH_70_logsTabFollowsTheFiles() async {
        let reads = LockIsolated(0)
        let clock = TestClock()
        let store = TestStore(initialState: MachineDetailFeature.State(machine: running)) { MachineDetailFeature() } withDependencies: {
            World(scenario: .busy20, delay: .zero, tick: .milliseconds(10)).clients.install(into: &$0)
            $0.continuousClock = clock
            $0.machinesClient.logs = { name in reads.withValue { $0 += 1 }; return MachineLog.samples(name) }
        }
        store.exhaustivity = .off
        await store.send(.selectTab(.logs))
        await store.receive(\.logsLoaded)
        #expect(store.state.logs.map(\.title) == ["Colima", "Lima", "Boot console"])
        #expect(store.state.shownLog?.title == "Colima")
        await clock.advance(by: .seconds(2))
        await store.receive(\.logsLoaded)
        #expect(reads.value == 2)
        await store.send(.chooseLog("Boot console"))
        #expect(store.state.shownLog?.exists == false)
        await store.send(.selectTab(.info))
        await clock.advance(by: .seconds(6))
        #expect(reads.value == 2, "no reads once the tab is left")
    }

    /// The Stats tab reads the machine's process every 2 s while it shows: CPU from two readings (100 % per core), memory from each, the inside
    /// of the machine (disk) every fifth reading; leaving the tab stops the reads; a stopped machine clears the charts and reads nothing (parity M2).
    @Test func CASE_MCH_85_statsTabReadsTheMachineProcess() async {
        let reads = LockIsolated(0)
        let inside = LockIsolated(0)
        let clock = TestClock()
        let store = TestStore(initialState: MachineDetailFeature.State(machine: running)) { MachineDetailFeature() } withDependencies: {
            World(scenario: .busy20, delay: .zero, tick: .milliseconds(10)).clients.install(into: &$0)
            $0.continuousClock = clock
            $0.date = .constant(Date(timeIntervalSinceReferenceDate: 1_000))
            $0.machinesClient.process = { _ in
                let n = reads.withValue { $0 += 1; return UInt64($0) }
                // 2 s apart, 0.5 s of CPU each: 25 %.
                return MachineProcessSample(pid: 77, cpuTimeNanos: n * 500_000_000, memoryBytes: Int64(n) << 30, wallNanos: n * 2_000_000_000)
            }
            $0.machinesClient.usage = { _ in inside.withValue { $0 += 1 }; return VMUsage(memoryUsedBytes: 1 << 30, memoryTotalBytes: 8 << 30, diskUsedBytes: 12 << 30, diskTotalBytes: 100 << 30) }
        }
        store.exhaustivity = .off
        await store.send(.selectTab(.stats))
        await store.receive(\.processSampled)
        #expect(store.state.processMemory == 1 << 30 && store.state.processCPU == nil && store.state.statsPoints.isEmpty)
        await store.receive(\.insideSampled)
        #expect(store.state.usage?.diskUsedBytes == 12 << 30)
        await clock.advance(by: .seconds(2))
        await store.receive(\.processSampled)
        #expect(store.state.processCPU == 25 && store.state.statsPoints.count == 1 && store.state.processMemory == 2 << 30)
        await clock.advance(by: .seconds(6))
        await store.receive(\.processSampled)
        await store.receive(\.processSampled)
        await store.receive(\.processSampled)
        #expect(reads.value == 5 && inside.value == 1, "the inside of the machine every fifth reading")
        await store.send(.selectTab(.info))
        await clock.advance(by: .seconds(10))
        #expect(reads.value == 5, "no reads once the tab is left")
        await store.send(.selectTab(.stats))
        await store.receive(\.processSampled)
        var stopped = running
        stopped.status = .stopped
        await store.send(.machineUpdated(stopped))
        #expect(store.state.statsPoints.isEmpty && store.state.lastProcess == nil)
        let before = reads.value
        await clock.advance(by: .seconds(10))
        #expect(reads.value == before, "a stopped machine is not read")
    }

    /// The machine's process could not be read (no ha.pid yet): the tab says so in plain words and keeps trying; another pid (the machine
    /// restarted) starts a new line (parity M2).
    @Test func CASE_MCH_86_statsTabMissingProcessAndNewPid() async {
        let store = detailStore(running, tab: .stats)
        await store.send(.processFailed(DeskError(.commandFailed, "The machine's process was not found", recovery: "Start the machine, or try again in a moment")))
        #expect(store.state.statsError?.message == "The machine's process was not found")
        await store.send(.processSampled(MachineProcessSample(pid: 1, cpuTimeNanos: 0, memoryBytes: 1, wallNanos: 1), at: Date()))
        #expect(store.state.statsError == nil)
        await store.send(.processSampled(MachineProcessSample(pid: 1, cpuTimeNanos: 1_000_000_000, memoryBytes: 1, wallNanos: 1_000_000_001), at: Date()))
        #expect(store.state.statsPoints.count == 1 && store.state.processCPU == 100)
        await store.send(.processSampled(MachineProcessSample(pid: 2, cpuTimeNanos: 5, memoryBytes: 1, wallNanos: 2_000_000_000), at: Date()))
        #expect(store.state.statsPoints.isEmpty && store.state.lastProcess?.pid == 2)
        #expect(MachineStatsText.notRunning("default") == "Start default to see its usage")
    }

    @Test func CASE_MCH_14_S14_infoLoads() async {
        let store = detailStore(running)
        await store.send(.onAppear)
        await store.receive(\.infoLoaded)
        #expect(store.state.config?.name == "default")
        #expect(store.state.usage != nil && store.state.engine != nil)
        let rows = MachineInfoRows.general(store.state.machine, config: store.state.config)
        #expect(rows.first { $0.id == "socket" }?.copyable == true)
        #expect(rows.first { $0.id == "address" }?.value == "192.168.106.2")
        let config = MachineInfoRows.configuration(MachinesSamples.config)
        #expect(Set(config.map(\.id)).isSuperset(of: ["mount-type", "mounts", "rosetta", "network-address", "dns", "env", "hostname", "ssh-agent", "forwarder"]))
        #expect(MachineInfoRows.live(MachinesSamples.usage).count == 4)
        // the disk in use is said in the unit of the Disk setting (m3-rev-1-05)
        let gib: Int64 = 1 << 30
        let usage = VMUsage(cpuPercent: 1, memoryUsedBytes: 2 * gib, memoryTotalBytes: 4 * gib, diskUsedBytes: 20 * gib, diskTotalBytes: 100 * gib, uptimeSeconds: 1)
        #expect(MachineInfoRows.live(usage).first { $0.id == "use-disk" }?.value == "20 GB of 100 GB")
        #expect(MachineInfoRows.uptime(7_380) == "2 h 3 min")
        let missing = detailStore(Machine(name: "nope", status: .running))
        await missing.send(.onAppear)
        await missing.receive(\.infoLoaded)
        #expect(missing.state.infoError?.code == .machineNotFound)
        await store.finish()
        await missing.finish()
    }

    /// The shell the Terminal tab draws: the opener the reducer keeps (from `ExecClient`, a dependency) feeds a `TerminalModel`, as the pane does.
    private func openedModel(_ machine: Machine) async -> (TerminalModel, Box<String>, TestStoreOf<MachineDetailFeature>) {
        let store = detailStore(machine)
        await store.send(.onAppear)
        await store.receive(\.infoLoaded)
        let opener = store.state.terminalOpener!
        let model = TerminalModel(title: machine.name) { size in try await opener.open(machine.name, size) }
        let text = Box("")
        model.onOutput = { text.set(text.get() + String(decoding: $0, as: UTF8.self)) }
        model.connect(size: TerminalSize(columns: 100, rows: 30))
        return (model, text, store)
    }

    @Test func CASE_MCH_15_S15_terminalOpens() async {
        let (model, text, store) = await openedModel(running)
        await store.send(.selectTab(.terminal))
        #expect(store.state.tab == .terminal)
        await waitFor(model.state == .connected && text.get().contains("Welcome to Ubuntu"))
        #expect(model.state == .connected)
        model.close()
        await store.finish()
    }

    @Test func CASE_MCH_16_S16_terminalInputAndEnd() async {
        let (model, text, store) = await openedModel(running)
        await waitFor(text.get().contains("colima:~$ "))
        model.send(Array("ls\n".utf8))
        await waitFor(text.get().contains("ls"))
        model.send(Array("exit\n".utf8))
        await waitFor(model.state == .exited(0))
        #expect(model.state.statusText == "Process exited with code 0." && model.state.canReconnect)
        // Reconnect opens a fresh session.
        text.set("")
        model.reconnect()
        await waitFor(model.state == .connected && text.get().contains("Welcome to Ubuntu"))
        model.close()
        await store.finish()
    }

    @Test func CASE_MCH_17_S17_terminalStopped() async {
        let stopped = Machine(name: "work", status: .stopped)
        let store = detailStore(stopped)
        await store.send(.selectTab(.terminal))
        #expect(store.state.tab == .terminal && store.state.machine.status != .running)
        await store.send(.onDisappear)
        await store.finish()
    }

    /// The terminal's opener comes from the dependency, so a test (or a preview) can replace it: the reducer holds no terminal session itself.
    @Test func CASE_MCH_21_S15_openerIsDependency() async {
        let opened = Box<[String]>([])
        let store = TestStore(initialState: MachineDetailFeature.State(machine: running)) { MachineDetailFeature() } withDependencies: {
            let world = World(scenario: .busy20, delay: .zero, tick: .milliseconds(10))
            world.clients.install(into: &$0)
            $0.execClient.machine = { name, _ in opened.set(opened.get() + [name]); return ScriptedTerminalSession() }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        _ = try? await store.state.terminalOpener?.open("default", TerminalSize())
        #expect(opened.get() == ["default"])
        await store.receive(\.infoLoaded)
        await store.finish()
    }
}

final class Box<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: T
    init(_ value: T) { self.value = value }
    func get() -> T { lock.withLock { value } }
    func set(_ v: T) { lock.withLock { value = v } }
}

@MainActor
func waitFor(_ what: @autoclosure () -> Bool) async {
    for _ in 0 ..< 400 where !what() { try? await Task.sleep(for: .milliseconds(5)) }
    #expect(what(), "timeout")
}
