import DeskBackend
import DeskKit
import Foundation
import Testing

/// The backend on the real adapters against the running fakes (`source Scripts/fake/env.sh b-backend busy-20`, then `swift test`).
/// Skipped unless COLIMA_PATH is the fake Colima and COLIMA_HOME a private /tmp/dk- folder, so it can never reach the real colima.
// FAKE-GAP: the fakes of FND-T3 were not on track/backend when this was written; it runs once they are.
@Suite struct IntegrationTests {
    static func fakeEnvironment() -> [String: String]? {
        let environment = ProcessInfo.processInfo.environment
        guard environment["COLIMA_PATH"]?.hasSuffix("fake-colima") == true, environment["COLIMA_HOME"]?.hasPrefix("/tmp/dk-") == true else { return nil }
        return environment
    }

    @Test
    func CASE_BKD_22_fakeColimaFlow() async throws {
        guard let environment = Self.fakeEnvironment() else { return }
        let backend = Backend.live(environment: environment)
        let clients = backend.clients
        // S01: both machines in Colima's order.
        let machines = try await clients.machines.list()
        #expect(machines.map(\.name).starts(with: ["default", "work"]))
        // S02: the running machine's Docker objects through its own socket.
        try await backend.refresh(machine: "default")
        let entry = try #require(await backend.store.state[machine: "default"])
        #expect(entry.problem == nil)
        #expect(entry.containers.count == 20)
        // S03 and S17: a stopped machine says why.
        await #expect(throws: DeskError.machineNotRunning("work")) { try await clients.containers.list("work") }
        // S10: start with Colima's progress lines, then stop.
        try await clients.machines.start("work")
        let start = try #require(await clients.operations.current().last)
        #expect(start.state == .succeeded && !start.progress.isEmpty)
        #expect(try await clients.machines.details("work").status == .running)
        try await clients.machines.stop("work")
        #expect(try await clients.machines.details("work").status == .stopped)
        // S08: the poller follows the Docker events of the running machine.
        await backend.pollOnce()
        #expect(await eventually { await backend.isFollowingEvents("default") })
        await backend.stopPolling()
    }
}
