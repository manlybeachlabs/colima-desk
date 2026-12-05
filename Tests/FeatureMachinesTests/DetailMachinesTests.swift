import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

@MainActor
struct MachinesDetailTests {
    private func detailStore(_ machine: Machine, scenario: Scenario = .busy20, tab: MachineDetailFeature.Tab = .info) -> TestStoreOf<MachineDetailFeature> {
        let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(10))
        let store = TestStore(initialState: MachineDetailFeature.State(machine: machine, tab: tab)) { MachineDetailFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.machineTerminalSlot = MachineTerminalSlot()
        }
        store.exhaustivity = .off
        return store
    }

    private var running: Machine { Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: "/tmp/colima-desk-fake/default/docker.sock", address: "192.168.106.2") }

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
        #expect(MachineInfoRows.uptime(7_380) == "2 h 3 min")
        let missing = detailStore(Machine(name: "nope", status: .running))
        await missing.send(.onAppear)
        await missing.receive(\.infoLoaded)
        #expect(missing.state.infoError?.code == .machineNotFound)
        await store.finish()
        await missing.finish()
    }

    @Test func CASE_MCH_15_S15_terminalOpens() async {
        let store = detailStore(running)
        await store.send(.selectTab(.terminal))
        #expect(store.state.tab == .terminal)
        await store.receive(\.connect)
        await store.receive(\.terminalOutput)
        #expect(store.state.phase == .connected)
        #expect(store.state.transcript.contains("Welcome to Ubuntu"))
        await store.send(.disconnect)
        await store.finish()
    }

    @Test func CASE_MCH_16_S16_terminalInputAndEnd() async {
        let store = detailStore(running)
        await store.send(.connect)
        await store.receive(\.terminalOutput)
        await store.send(.binding(.set(\.input, "ls")))
        await store.send(.sendInput)
        #expect(store.state.input == "")
        await store.receive(\.terminalOutput)
        await store.send(.binding(.set(\.input, "exit")))
        await store.send(.sendInput)
        await store.receive(\.terminalEnded)
        #expect(store.state.phase == .ended(exitCode: 0))
        await store.send(.clearTranscript)
        #expect(store.state.transcript == "")
        #expect(TerminalText.clean(Array("\u{1B}[32mgreen\u{1B}[0m\r\nnext".utf8)) == "green\nnext")
        await store.finish()
    }

    @Test func CASE_MCH_17_S17_terminalStopped() async {
        let stopped = Machine(name: "work", status: .stopped)
        let store = detailStore(stopped)
        await store.send(.selectTab(.terminal))
        #expect(store.state.phase == .idle)
        await store.send(.connect)
        #expect(store.state.phase == .failed(.machineNotRunning("work")))
        await store.finish()
    }
}
