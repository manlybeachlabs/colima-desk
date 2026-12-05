import DeskBackend
import DeskKit
import Foundation
import Testing

@Suite struct LifecycleTests {
    @Test
    func CASE_BKD_20_startOnlyWhenStopped() {
        #expect(MachineLifecycle.isAllowed(.start, status: .stopped))
        #expect(MachineLifecycle.isAllowed(.start, status: .error))
        #expect(!MachineLifecycle.isAllowed(.start, status: .running))
        #expect(MachineLifecycle.refusal(.start, machine: "w", status: .running)?.message == "Machine w is already running")
    }

    @Test
    func CASE_BKD_20_stopRestartAndCreateRules() {
        #expect(MachineLifecycle.isAllowed(.stop, status: .running))
        #expect(!MachineLifecycle.isAllowed(.stop, status: .stopped))
        #expect(MachineLifecycle.isAllowed(.restart, status: .running))
        #expect(!MachineLifecycle.isAllowed(.restart, status: .stopped))
        #expect(MachineLifecycle.isAllowed(.create, status: nil))
        #expect(MachineLifecycle.refusal(.create, machine: "w", status: .stopped)?.code == .machineExists)
        #expect(MachineLifecycle.refusal(.delete, machine: "ghost", status: nil)?.code == .machineNotFound)
        #expect(MachineLifecycle.targetStatus(of: .stop) == .stopped)
        #expect(MachineLifecycle.busyStatus(of: .start) == .starting)
    }

    @Test
    func CASE_BKD_21_singleFlightCoalesces() async {
        let flight = SingleFlight()
        let counter = Counter()
        await withTaskGroup(of: Void.self) { group in
            for _ in 0..<10 {
                group.addTask {
                    await flight.run("k") {
                        await counter.bump()
                        try? await Task.sleep(for: .milliseconds(30))
                    }
                }
            }
        }
        let runs = await counter.value
        #expect(runs >= 1 && runs <= 2)
    }
}

actor Counter {
    var value = 0
    func bump() { value += 1 }
}
