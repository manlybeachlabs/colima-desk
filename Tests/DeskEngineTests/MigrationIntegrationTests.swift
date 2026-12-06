import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// migrate-S04..S06: the copy over two fake engines: the private env's `default` (busy-20, DESK_FAKE_DOCKER_SOCKET) and a Docker Desktop stand-in
/// this test starts itself (`$FAKE_DOCKERD_PATH --scenario docker-desktop`) and ends by its PID.
@Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"] != nil
                             && ProcessInfo.processInfo.environment["FAKE_DOCKERD_PATH"] != nil
                             && (ProcessInfo.processInfo.environment["FAKE_DOCKER_SCENARIO"] ?? "busy-20") == "busy-20")) struct MigrationIntegrationTests {
    /// Starts Docker Desktop's stand-in on a socket of its own; `fail` names the item that cannot be read.
    static func desktop(fail: String? = nil) throws -> (Process, String) {
        let socket = "/tmp/dk-mig-\(UInt32.random(in: 0..<1_000_000)).sock"
        let process = Process()
        process.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["FAKE_DOCKERD_PATH"]!)
        process.arguments = ["--socket", socket, "--scenario", "docker-desktop", "--profile", "docker-desktop"] + (fail.map { ["--fail", $0] } ?? [])
        process.standardOutput = FileHandle.nullDevice
        try process.run()
        for _ in 0..<100 where !FileManager.default.fileExists(atPath: socket) { usleep(50_000) }
        return (process, socket)
    }

    static func stop(_ process: Process, _ socket: String) {
        process.terminate()
        process.waitUntilExit()
        unlink(socket)
    }

    var target: DockerEngine { DockerEngine(socketPath: ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"] ?? "") }

    @Test func CASE_MIG_04_imagesStreamVolumesAndContainers() async throws {
        let (process, socket) = try Self.desktop()
        defer { Self.stop(process, socket) }
        let source = DockerEngine(socketPath: socket)
        #expect(await DockerMigration.answers(source))
        let migration = DockerMigration(source: source, target: target)
        let inventory = try await migration.inventory()
        #expect(inventory.images.map(\.name).sorted() == ["acme/store-api:1.4", "alpine:3.20", "nginx:1.27", "postgres:16"])
        #expect(Set(inventory.volumes.map(\.name)) == ["store_db-data", "uploads"])
        #expect(inventory.containers.map(\.name).sorted() == ["scratchpad", "store-db-1", "store-web-1"])
        #expect(inventory.containers.first { $0.name == "store-web-1" }?.project == "store")
        #expect(inventory.containers.first { $0.name == "scratchpad" }?.bindPaths == ["/Users/Shared/scratch"])
        let names = try await migration.targetNames()
        let plan = MigrationPlan.make(inventory, target: names, kinds: Set(MigrationKind.allCases))
        #expect(plan.skipped.map(\.name).contains("nginx:1.27"))
        // The image: streamed save → load, the amd64 platform kept.
        let api = try #require(plan.items.first { $0.name == "acme/store-api:1.4" })
        let moved = ByteBox()
        try await migration.copy(api) { moved.set($0) }
        #expect(moved.value > 0)
        let images = DockerImages(engine: target)
        let loaded = try await images.list().first { $0.tags.contains("acme/store-api:1.4") }
        #expect(loaded != nil)
        #expect(loaded?.architecture == "amd64")
        // The volume: made with its labels and filled through the helpers (both removed after).
        let volumeName = "store_db-data"
        if !names.volumes.contains(volumeName) {
            let volume = try #require(plan.items.first { $0.name == volumeName })
            try await migration.copy(volume) { _ in }
            let made = try await DockerVolumes(engine: target).volumes().first { $0.name == volumeName }
            #expect(made?.labels["com.docker.compose.project"] == "store")
            #expect((made?.sizeBytes ?? 0) > 0)
        }
        // The containers: re-created stopped, Compose labels and the project network kept, the bind path kept.
        for name in ["store-db-1", "store-web-1", "scratchpad"] {
            let item = try #require(plan.items.first { $0.name == name })
            try await migration.copy(item) { _ in }
        }
        let made = try await DockerContainers(engine: target).containers()
        let web = try #require(made.first { $0.name == "store-web-1" })
        #expect(web.state != .running)
        #expect(web.labels["com.docker.compose.project"] == "store")
        #expect(try await DockerNetworks(engine: target).networks().contains { $0.name == "store_default" })
        let details = try await DockerContainers(engine: target).inspect(try #require(made.first { $0.name == "scratchpad" }).id)
        #expect(details.container.mounts.contains { $0.source == "/Users/Shared/scratch" })
        // No helper is left on either side.
        #expect(try await DockerContainers(engine: target).containers().allSatisfy { $0.labels[VolumeHelper.label] == nil })
        #expect(try await DockerContainers(engine: source).containers().allSatisfy { $0.labels[VolumeHelper.label] == nil })
        // Docker Desktop is unchanged.
        let after = try await migration.inventory()
        #expect(after.images.map(\.name).sorted() == inventory.images.map(\.name).sorted())
        #expect(after.volumes.sorted { $0.name < $1.name } == inventory.volumes.sorted { $0.name < $1.name })
        #expect(after.containers.sorted { $0.name < $1.name } == inventory.containers.sorted { $0.name < $1.name })
        for name in ["store-db-1", "store-web-1", "scratchpad"] {
            if let id = made.first(where: { $0.name == name })?.id { try? await DockerContainers(engine: target).remove(id, force: true) }
        }
    }

    @Test func CASE_MIG_05_oneItemFails() async throws {
        let (process, socket) = try Self.desktop(fail: "uploads")
        defer { Self.stop(process, socket) }
        let migration = DockerMigration(source: DockerEngine(socketPath: socket), target: target)
        let inventory = try await migration.inventory()
        let uploads = MigrationItem(.volume(try #require(inventory.volumes.first { $0.name == "uploads" })))
        await #expect(throws: (any Error).self) { try await migration.copy(uploads) { _ in } }
        // The half-made volume is removed again.
        #expect(try await !DockerVolumes(engine: target).volumes().contains { $0.name == "uploads" })
    }
}

final class ByteBox: @unchecked Sendable {
    private let lock = NSLock()
    private var bytes: Int64 = 0
    func set(_ value: Int64) { lock.lock(); bytes = value; lock.unlock() }
    var value: Int64 { lock.lock(); defer { lock.unlock() }; return bytes }
}
