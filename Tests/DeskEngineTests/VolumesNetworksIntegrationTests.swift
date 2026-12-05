import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// The adapters against the running fake Docker engine (`source Scripts/fake/env.sh <id> busy-20` sets DESK_FAKE_DOCKER_SOCKET).
@Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"] != nil
                             && (ProcessInfo.processInfo.environment["FAKE_DOCKER_SCENARIO"] ?? "busy-20") == "busy-20")) struct VolumesNetworksIntegrationTests {
    var engine: DockerEngine { DockerEngine(socketPath: ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"] ?? "") }

    @Test func S03_S04_volumesRoundTrip() async throws {
        let volumes = DockerVolumes(engine: engine)
        let before = try await volumes.volumes()
        #expect(before.count >= 5)
        #expect(before.contains { $0.sizeBytes != nil })
        let name = "volnet-it-\(UInt32.random(in: 0..<1_000_000))"
        let created = try await volumes.createVolume(name)
        #expect(created.name == name)
        #expect(try await volumes.volumes().contains { $0.name == name })
        try await volumes.removeVolume(name, force: false)
        #expect(!(try await volumes.volumes().contains { $0.name == name }))
        let error = await #expect(throws: DeskError.self) { try await volumes.removeVolume(name, force: false) }
        #expect(error?.code == .volumeNotFound)
    }

    @Test func S10_S11_networksRoundTrip() async throws {
        let networks = DockerNetworks(engine: engine)
        let before = try await networks.networks()
        #expect(before.count >= 4)
        #expect(before.contains { $0.name == "bridge" })
        let name = "volnet-it-\(UInt32.random(in: 0..<1_000_000))"
        let created = try await networks.createNetwork(name, driver: "bridge")
        #expect(created.name == name)
        #expect(try await networks.inspect(name).id == created.id)
        try await networks.removeNetwork(name)
        let missing = await #expect(throws: DeskError.self) { try await networks.inspect(name) }
        #expect(missing?.code == .networkNotFound)
        let inUse = await #expect(throws: DeskError.self) { try await networks.removeNetwork("shop_default") }
        #expect(inUse?.code == .inUse)
        let builtIn = await #expect(throws: DeskError.self) { try await networks.removeNetwork("bridge") }
        #expect(builtIn?.code == .invalidInput)
    }

    // b-rev-3-01: a named unused volume is removed by prune.
    @Test func S07_pruneRemovesNamedUnusedVolume() async throws {
        let volumes = DockerVolumes(engine: engine)
        let name = "volnet-prune-\(UInt32.random(in: 0..<1_000_000))"
        _ = try await volumes.createVolume(name)
        let result = try await volumes.pruneVolumes()
        #expect(result.deleted.contains(name))
        #expect(!(try await volumes.volumes().contains { $0.name == name }))
        #expect(try await volumes.volumes().contains { $0.name == "shop_db-data" }) // used by a container: stays
    }

    @Test func S14_pruneRemovesUnusedNetwork() async throws {
        let networks = DockerNetworks(engine: engine)
        let name = "volnet-prune-\(UInt32.random(in: 0..<1_000_000))"
        _ = try await networks.createNetwork(name, driver: "bridge")
        let result = try await networks.pruneNetworks()
        #expect(result.deleted.contains(name))
        #expect(!(try await networks.networks().contains { $0.name == name }))
        #expect(try await networks.networks().contains { $0.name == "shop_default" })
    }
}
