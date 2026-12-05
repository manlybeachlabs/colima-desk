import DeskBackend
import DeskKit
import Foundation
import Testing

/// containers-engine S10: a Compose project acts as one, through the backend's client (the one `cdesk` and the app call).
@Suite struct ProjectActionTests {
    static func member(_ service: String, _ state: ContainerState, age: Double, after: [String] = []) -> Container {
        Container(id: "id-\(service)", name: "shop-\(service)-1", image: "img", state: state, status: state.rawValue,
                  created: Date(timeIntervalSince1970: 1_000_000 - age),
                  labels: ["com.docker.compose.depends_on": after.map { "\($0):service_started:false" }.joined(separator: ",")],
                  composeProject: "shop", composeService: service)
    }

    /// As the engine lists them: newest first, so web comes first and db last.
    static func shop(_ states: [String: ContainerState] = [:]) -> [Container] {
        [member("web", states["web"] ?? .running, age: 10, after: ["api"]),
         member("api", states["api"] ?? .running, age: 20, after: ["db"]),
         member("db", states["db"] ?? .running, age: 30)]
    }

    @Test func S10_stopTakesDependentsFirst() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop())
        let results = try await rig.clients.containers.projectAction("default", "shop", .stop)
        #expect(results.map(\.name) == ["shop-web-1", "shop-api-1", "shop-db-1"])
        #expect(results.allSatisfy { $0.outcome == .done })
        #expect(await rig.docker.performed() == ["stop:id-web", "stop:id-api", "stop:id-db"])
    }

    @Test func S10_startTakesDependenciesFirstEvenWhenTheListIsNewestFirst() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop(["web": .exited, "api": .exited, "db": .exited]))
        _ = try await rig.clients.containers.projectAction("default", "shop", .start)
        #expect(await rig.docker.performed() == ["start:id-db", "start:id-api", "start:id-web"])
    }

    @Test func S10_withoutDependsOnTheCreationTimeOrders() async throws {
        let rig = Rig()
        var members = Self.shop(["web": .exited, "api": .exited, "db": .exited])
        for index in members.indices { members[index].labels = [:] }
        await rig.docker.setContainers(members)
        _ = try await rig.clients.containers.projectAction("default", "shop", .start)
        #expect(await rig.docker.performed() == ["start:id-db", "start:id-api", "start:id-web"])
    }

    @Test func S10_membersAlreadyInTheTargetStateAreSkipped() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop(["web": .exited, "api": .paused, "db": .running]))
        let started = try await rig.clients.containers.projectAction("default", "shop", .start)
        let byName = Dictionary(uniqueKeysWithValues: started.map { ($0.name, $0) })
        #expect(byName["shop-db-1"]?.outcome == .skipped)
        // A paused member is unpaused, not started (the engine answers 409 to a start).
        #expect(byName["shop-api-1"]?.outcome == .done && byName["shop-api-1"]?.performed == "unpause")
        #expect(byName["shop-web-1"]?.outcome == .done)
        #expect(await rig.docker.performed() == ["unpause:id-api", "start:id-web"])

        let rig2 = Rig()
        await rig2.docker.setContainers(Self.shop(["web": .exited]))
        let stopped = try await rig2.clients.containers.projectAction("default", "shop", .stop)
        #expect(stopped.first { $0.name == "shop-web-1" }?.outcome == .skipped)
        #expect(await rig2.docker.performed() == ["stop:id-api", "stop:id-db"])
    }

    @Test func S10_aFailingMemberDoesNotStopTheOthers() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop())
        await rig.docker.fail("stop:id-api", with: DeskError(.inUse, "boom"))
        let results = try await rig.clients.containers.projectAction("default", "shop", .stop)
        #expect(results.map(\.outcome) == [.done, .failed, .done])
        #expect(results[1].error?.message == "boom")
        #expect(await rig.docker.performed() == ["stop:id-web", "stop:id-api", "stop:id-db"])
    }

    @Test func S10_removeProjectGoesDependentsFirstAndUnknownProjectThrows() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop())
        let results = try await rig.clients.containers.removeProject("default", "shop", true)
        #expect(results.map(\.name) == ["shop-web-1", "shop-api-1", "shop-db-1"])
        #expect(await rig.docker.performed() == ["remove:id-web", "remove:id-api", "remove:id-db"])
        await #expect(throws: DeskError.self) { _ = try await rig.clients.containers.projectAction("default", "nope", .stop) }
    }

    @Test func S08_pauseAndUnpauseThroughTheClient() async throws {
        let rig = Rig()
        await rig.docker.setContainers(Self.shop())
        try await rig.clients.containers.pause("default", "id-web")
        #expect(await rig.docker.states()["shop-web-1"] == .paused)
        try await rig.clients.containers.unpause("default", "id-web")
        #expect(await rig.docker.states()["shop-web-1"] == .running)
    }
}
