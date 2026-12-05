import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// containers-engine S02 and the adapter against the running fakes. Runs when `DESK_FAKE_DOCKER_SOCKET` names a fake-dockerd socket
/// (`source Scripts/fake/env.sh b-docker busy-20` sets it); without it the test is reported as skipped.
@Suite struct DockerIntegrationTests {
    static let socketPath = ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"]

    @Test(.enabled(if: socketPath != nil)) func S02_adapterTalksToTheFakeEngineOnItsSocket() async throws {
        let socket = try #require(Self.socketPath)
        let docker = DockerContainers(engine: DockerEngine(socketPath: socket))
        let all = try await docker.containers()
        #expect(!all.isEmpty)
        let loose = try #require(all.first { $0.composeProject == nil && $0.state == .running })
        let details = try await docker.inspect(loose.id)
        #expect(details.container.id == loose.id)
        try await docker.perform(.stop, on: loose.id)
        #expect(try await docker.inspect(loose.id).container.state == .exited)
        try await docker.perform(.start, on: loose.id)
        var count = 0
        for try await _ in docker.logs(loose.id, options: LogOptions(tail: 3, follow: false)) { count += 1 }
        #expect(count <= 3)
    }
}
