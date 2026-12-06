import DeskBackend
import DeskKit
import Foundation
import Testing

/// The backend on the real adapters against the running fakes (`source Scripts/fake/env.sh b-backend busy-20`, then `swift test`).
/// Skipped unless COLIMA_PATH is the fake Colima and COLIMA_HOME a private /tmp/dk- folder, so it can never reach the real colima.
@Suite struct IntegrationTests {
    static func fakeEnvironment() -> [String: String]? {
        let environment = ProcessInfo.processInfo.environment
        guard let path = environment["COLIMA_PATH"], path.hasPrefix("/tmp/dk-") || path.hasSuffix("fake-colima"), environment["COLIMA_HOME"]?.hasPrefix("/tmp/dk-") == true,
              environment["FAKE_COLIMA_SCENARIO"] ?? environment["FAKE_DOCKER_SCENARIO"] == "busy-20" else { return nil }   // the world this test counts
        return environment
    }

    @Test(.enabled(if: IntegrationTests.fakeEnvironment() != nil, "needs the fakes: source Scripts/fake/env.sh <id> busy-20"))
    func CASE_BKD_22_fakeColimaFlow() async throws {
        let environment = try #require(Self.fakeEnvironment())
        let backend = Backend.live(environment: environment)
        let clients = backend.clients
        // S01: every machine in Colima's order, default first.
        let machines = try await clients.machines.list()
        #expect(machines.first?.name == "default")
        let other = try #require(machines.last { $0.name != "default" })
        // S02 and S19: the running machine's Docker objects through its own socket (from `colima status`).
        try await backend.refresh(machine: "default")
        let entry = try #require(await backend.store.state[machine: "default"])
        #expect(entry.problem == nil)
        #expect(entry.containers.count == 20)
        #expect(!entry.images.isEmpty)
        // containers-list-S46: a volume's helper container (label cx.castle.colima-desk.helper) is in Docker's list but never in ours.
        let volume = try #require(try await clients.volumes.list("default").first)
        let helper = try await clients.volumes.openHelper("default", volume.name)
        #expect(try await clients.containers.list("default").count == 20)
        #expect(try await !clients.containers.list("default").contains { $0.id == helper })
        try await backend.refresh(machine: "default")
        #expect(await backend.store.state[machine: "default"]?.containers.count == 20)
        await clients.volumes.closeHelper("default", helper)
        // S10: stop and start with Colima's progress lines.
        if other.status == .running { try await clients.machines.stop(other.name) }
        // S03 and S17: a stopped machine says why.
        await #expect(throws: DeskError.machineNotRunning(other.name)) { try await clients.containers.list(other.name) }
        try await clients.machines.start(other.name)
        let start = try #require(await clients.operations.current().last)
        #expect(start.kind == .start && start.state == .succeeded && !start.progress.isEmpty)
        #expect(try await clients.machines.details(other.name).status == .running)
        // S08: the poller follows the Docker events of the running machine.
        await backend.pollOnce()
        #expect(await eventually { await backend.isFollowingEvents("default") })
        await backend.stopPolling()
    }
}
