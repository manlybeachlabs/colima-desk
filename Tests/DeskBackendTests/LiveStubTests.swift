import DeskBackend
import DeskKit
import Testing

/// Until the adapter jobs land, every live client answers `notBuiltYet` (and compiles against the frozen interfaces).
@Suite struct LiveStubTests {
    @Test func liveStubsThrowNotBuiltYet() async {
        let clients = Backend().clients
        await #expect(throws: DeskError.notBuiltYet) { try await clients.machines.list() }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.containers.list(machine: "default") }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.images.list(machine: "default") }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.volumes.list(machine: "default") }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.networks.list(machine: "default") }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.kube.pods(machine: "default", namespace: nil) }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.context.dockerContexts() }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.settings.load() }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.system.hostResources() }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.archive.list(machine: "m", id: "c", path: "/") }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.exec.machine(name: "m", size: TerminalSize()) }
        await #expect(throws: DeskError.notBuiltYet) { try await clients.operations.cancel(id: .init()) }
        await #expect(throws: DeskError.notBuiltYet) {
            for try await _ in clients.stats.machine(name: "m") {}
        }
    }
}
