import DeskFakes
import DeskKit
import Foundation
import Testing

@Suite struct WorldStateTests {
    @Test func startGoesThroughStartingToRunning() async throws {
        let world = World(scenario: .busy20, delay: .milliseconds(20))
        let clients = world.clients
        let start = Task { try await clients.machines.start(name: "work") }
        try await Task.sleep(for: .milliseconds(30))
        #expect(try await clients.machines.details(name: "work").status == .starting)
        try await start.value
        let work = try await clients.machines.details(name: "work")
        #expect(work.status == .running)
        #expect(work.dockerSocket != nil)
        let operations = await clients.operations.current()
        #expect(operations.last?.kind == .start)
        #expect(operations.last?.progress.isEmpty == false)
    }

    @Test func dockerCallsNeedARunningMachine() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        await #expect(throws: DeskError.machineNotRunning("work")) { try await world.clients.containers.list(machine: "work") }
    }

    @Test func deleteRemovesTheMachine() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        try await world.clients.machines.delete(name: "work", withData: true)
        #expect(try await world.clients.machines.list().map(\.name) == ["default"])
    }

    @Test func pullAddsTheImageWithProgress() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        var statuses: [String] = []
        for try await progress in world.clients.images.pull(machine: "default", reference: "busybox:1.37") { statuses.append(progress.status) }
        #expect(statuses.contains("Downloading"))
        #expect(statuses.last == "Status: Downloaded newer image for busybox:1.37")
        #expect(try await world.clients.images.list(machine: "default").contains { $0.tags == ["busybox:1.37"] })
    }

    @Test func removingARunningContainerNeedsForce() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        await #expect(throws: DeskError.self) { try await world.clients.containers.remove(machine: "default", id: "shop-web-1", force: false) }
        try await world.clients.containers.remove(machine: "default", id: "shop-web-1", force: true)
        #expect(try await world.clients.containers.list(machine: "default").count == 19)
    }

    @Test func busy20HasTheAgreedShape() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        let containers = try await world.clients.containers.list(machine: "default")
        let grouped = ComposeProject.group(containers)
        #expect(grouped.projects.map(\.name) == ["blog", "metrics", "shop"])
        #expect(grouped.loose.count == 6)
        #expect(try await world.clients.images.list(machine: "default").count == 12)
        #expect(try await world.clients.volumes.list(machine: "default").count == 6)
        #expect(try await world.clients.networks.list(machine: "default").count == 4)
    }

    @Test func noColimaSaysSo() async throws {
        let world = World(scenario: .noColima, delay: .zero)
        #expect(try await world.clients.system.colimaPath() == nil)
        await #expect(throws: DeskError.colimaNotInstalled) { try await world.clients.machines.list() }
    }

    @Test func installAsPreviewSetsPreviewValues() async throws {
        World(scenario: .busy20, delay: .zero).installAsPreview()
        #expect(try await MachinesClient.previewValue.list().count == 2)
    }
}

@Suite struct FakeLookDataTests {
    @Test func blogMysqlRunsMysqld() async throws {
        let c = World(scenario: .busy20, delay: .zero, tick: .milliseconds(1)).clients
        let d = try await c.containers.inspect(machine: "default", id: "blog-mysql-1")
        #expect(d.command == ["docker-entrypoint.sh", "mysqld"])
    }

    @Test func diskCountersGrowSmoothly() async throws {
        let c = World(scenario: .busy20, delay: .zero, tick: .milliseconds(1)).clients
        var rates: [Int64] = []
        var last: Int64?
        var iterator = c.stats.container(machine: "default", id: "blog-mysql-1").makeAsyncIterator()
        for _ in 0..<40 {
            guard let s = try await iterator.next() else { break }
            let total = s.blockReadBytes + s.blockWriteBytes
            if let last { rates.append(total - last) }
            last = total
        }
        #expect(rates.count > 30 && rates.allSatisfy { $0 > 0 } && Set(rates).count > 20)
    }
}
