import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// Runs against the fake Docker engine when `DESK_FAKE_DOCKER_SOCKET` names its socket (set it after `source Scripts/fake/env.sh b-images busy-20`);
/// otherwise it is skipped (reported as skipped, not passed).
@Suite(.enabled(if: ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"].map { !$0.isEmpty } ?? false)) struct ImagesIntegrationTests {
    @Test func images_engine_S01_integrationListPullRemovePrune() async throws {
        let socket = ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"] ?? ""
        let images = DockerImages(engine: DockerEngine(socketPath: socket))
        let before = try await images.list()
        #expect(!before.isEmpty)
        var layers = Set<String>()
        for try await p in images.pull("alpine:3.19") { if let l = p.layer { layers.insert(l) } }
        #expect(!layers.isEmpty)
        let pulled = try await images.list()
        let id = try #require(pulled.first { $0.tags.contains("alpine:3.19") }?.id)
        try await images.remove(id, force: false)
        let pruned = try await images.prune(all: true)
        #expect(!pruned.deleted.isEmpty && pruned.reclaimedBytes > 0)
        do { try await images.remove(id, force: false); Issue.record("expected not found") } catch let e as DeskError { #expect(e.code == .imageNotFound) }
    }
}
