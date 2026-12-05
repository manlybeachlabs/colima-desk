import Foundation
import Testing
@testable import FakeDockerEngine

/// colima-desktop's real client (copied into this test target, MIT) against fake-dockerd.
@Suite(.timeLimit(.minutes(1))) struct RealClientTests {
    func engine() throws -> (TestEngine, DockerEngineClient) {
        let e = try TestEngine(.busy20, fixedClock: false, tick: 0.05)
        return (e, DockerEngineClient(socketPath: e.socket))
    }

    @Test func listsContainersWithComposeLabelsAndStates() async throws {
        let (eng, client) = try engine()
        defer { withExtendedLifetime(eng) {} }
        try await client.verifyCompatibility()
        let list = try await client.containers()
        #expect(list.count == 20)
        #expect(list.filter { $0.state == .running }.count == 14)
        let shop = list.filter { $0.labels[Container.composeProjectLabel] == "shop" }
        #expect(shop.count == 6 && Set(shop.compactMap { $0.labels[Container.composeServiceLabel] }) == ["web", "api", "db", "redis", "worker", "migrate"])
        let web = try #require(list.first { $0.name == "shop-web-1" })
        #expect(web.ports.contains { $0.publicPort == 8080 && $0.privatePort == 80 })
        let details = try await client.inspect(containerID: web.id)
        #expect(details.id == web.id)
        let summary = try await client.summary()
        #expect(summary.containersTotal == 20 && summary.containersRunning == 14 && summary.cpuCount == 4)
        let df = try await client.diskUsage()
        #expect(df.images.count == 12 && df.volumes.count == 6 && df.containers.count == 20)
    }

    @Test func actionsChangeState() async throws {
        let (eng, client) = try engine()
        defer { withExtendedLifetime(eng) {} }
        let web = try #require(try await client.containers().first { $0.name == "shop-web-1" })
        try await client.perform(.stop, containerID: web.id)
        #expect(try await client.containers().first { $0.id == web.id }?.state == .exited)
        try await client.perform(.start, containerID: web.id)
        #expect(try await client.containers().first { $0.id == web.id }?.state == .running)
        try await client.perform(.stop, containerID: web.id)
        try await client.perform(.remove, containerID: web.id)
        #expect(try await client.containers().contains { $0.id == web.id } == false)
    }

    @Test func followsLogs() async throws {
        let (e, client) = try engine()
        defer { withExtendedLifetime(e) {} }
        let web = try #require(try await client.containers().first { $0.name == "shop-web-1" })
        let stream = client.logs(containerID: web.id, options: LogOptions(follow: true, tail: 3))
        var collected: [LogLine] = []
        nonisolated(unsafe) let engineRef = e
        let ticker = Task {
            for _ in 0..<10 { try await Task.sleep(for: .milliseconds(100)); engineRef.world.tickLogs() }
        }
        defer { ticker.cancel() }
        for try await batch in stream {
            collected += batch
            if collected.count >= 6 { break }
        }
        #expect(collected.count >= 6)
        #expect(collected.allSatisfy { $0.timestamp != nil && !$0.text.isEmpty })
        #expect(collected.prefix(3).allSatisfy { $0.text.contains("GET") || $0.text.contains("WARN") || $0.text.contains("INFO") })
    }

    @Test func receivesEvents() async throws {
        let (eng, client) = try engine()
        defer { withExtendedLifetime(eng) {} }
        let web = try #require(try await client.containers().first { $0.name == "shop-web-1" })
        let events = client.events()
        let actor = Task { () -> [DockerEvent] in
            var got: [DockerEvent] = []
            for try await e in events { got.append(e); if got.contains(where: { $0.action == "stop" }) { break } }
            return got
        }
        try await Task.sleep(for: .milliseconds(300))
        try await client.perform(.stop, containerID: web.id)
        let got = try await actor.value
        #expect(got.map(\.action).contains("die") && got.contains { $0.actorID == web.id })
    }

    @Test func runsAnExecSession() async throws {
        let (eng, client) = try engine()
        defer { withExtendedLifetime(eng) {} }
        let web = try #require(try await client.containers().first { $0.name == "shop-web-1" })
        let session = try await client.exec(containerID: web.id, command: ["/bin/sh"], size: TerminalSize(columns: 100, rows: 30))
        try await session.write(Array("echo from the fake\n".utf8))
        try await session.write(Array("ls /app\n".utf8))
        try await session.resize(TerminalSize(columns: 120, rows: 40))
        try await session.write(Array("exit 7\n".utf8))
        var text = ""
        for try await chunk in session.output { text += String(decoding: chunk, as: UTF8.self) }
        #expect(text.contains("from the fake\r\n"))
        #expect(text.contains("config.json"))
        try await Task.sleep(for: .milliseconds(100))
        #expect(try await session.exitCode() == 7)
    }

    @Test func pullsAnImageWithProgress() async throws {
        let (eng, client) = try engine()
        defer { withExtendedLifetime(eng) {} }
        let ref = try #require(ImageReference("redis:8"))
        var messages: [PullMessage] = []
        for try await m in client.pullImage(ref) { messages.append(m) }
        #expect(messages.contains { $0.status == "Downloading" })
        #expect(messages.last?.status?.contains("Downloaded newer image") == true)
    }
}
