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
