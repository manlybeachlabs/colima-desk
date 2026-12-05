import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// Runs against the fake Docker engine when `DESK_FAKE_DOCKER_SOCKET` names its socket (set it after `source Scripts/fake/env.sh b-images busy-20`);
/// otherwise it does nothing, so the gate stays green on a bare checkout.
@Suite struct ImagesIntegrationTests {
    @Test func images_engine_S01_integrationListPullRemovePrune() async throws {
        guard let socket = ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"], !socket.isEmpty else { return }
        let images = DockerImages(engine: DockerEngine(socketPath: socket))
        let before = try await images.list()
        #expect(!before.isEmpty)
        var layers = Set<String>()
        for try await p in images.pull("alpine:3.19") { if let l = p.layer { layers.insert(l) } }
        #expect(!layers.isEmpty)
        let pulled = try await images.list()
        let id = try #require(pulled.first { $0.tags.contains("alpine:3.19") }?.id)
        try await images.remove(id, force: false)
        _ = try await images.prune(all: false)
        do { try await images.remove(id, force: false); Issue.record("expected not found") } catch let e as DeskError { #expect(e.code == .imageNotFound) }
    }
}
