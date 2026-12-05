import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// Runs against the fake Docker Engine (`source Scripts/fake/env.sh <job> busy-20`); skipped when no socket is given.
struct StatsIntegrationTests {
    static let socket = ProcessInfo.processInfo.environment["DESK_FAKE_DOCKER_SOCKET"]

    func containers(_ engine: DockerEngine, all: Bool) async throws -> [(id: String, name: String, state: String)] {
        let response = try await engine.send("GET", "/containers/json?all=\(all ? 1 : 0)", allowed: [200])
        let list = try JSONSerialization.jsonObject(with: Data(response.body)) as? [[String: Any]] ?? []
        return list.map { ($0["Id"] as? String ?? "", (($0["Names"] as? [String])?.first ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "/")), $0["State"] as? String ?? "") }
    }

    @Test(.enabled(if: socket != nil)) func S06_streamSamples() async throws {
        let engine = DockerEngine(socketPath: Self.socket!)
        // The oldest running container: DockerIntegrationTests stops and starts the newest loose one at the same time.
        let running = try #require(try await containers(engine, all: false).last { $0.state == "running" })
        let adapter = DockerStatsAdapter(engine: engine)
        var samples: [ContainerStats] = []
        let started = Date()
        for try await sample in adapter.stats(running.id) {
            samples.append(sample)
            if samples.count == 3 { break }
        }
        #expect(samples.count == 3)
        #expect(samples.allSatisfy { $0.containerID == running.id && $0.memoryBytes > 0 && $0.memoryLimitBytes > 0 })
        #expect(samples.last!.cpuPercent > 0)
        #expect(samples[2].networkRxBytes >= samples[1].networkRxBytes)
        #expect(Date().timeIntervalSince(started) < 10)
        // by name too
        for try await sample in adapter.stats(running.name) { #expect(sample.memoryBytes > 0); break }
    }

    @Test(.enabled(if: socket != nil)) func S07_stoppedZeros() async throws {
        let engine = DockerEngine(socketPath: Self.socket!)
        let stopped = try #require(try await containers(engine, all: true).first(where: { $0.state == "exited" }))
        var seen = 0
        for try await sample in DockerStatsAdapter(engine: engine).stats(stopped.id) {
            #expect(sample.cpuPercent == 0 && sample.memoryBytes == 0 && sample.memoryLimitBytes == 0)
            #expect(sample.networkRxBytes == 0 && sample.networkTxBytes == 0 && sample.blockReadBytes == 0 && sample.blockWriteBytes == 0 && sample.pids == 0)
            seen += 1
            break
        }
        #expect(seen == 1)
    }

    @Test(.enabled(if: socket != nil)) func S08_unknownContainer() async {
        let engine = DockerEngine(socketPath: Self.socket!)
        do {
            for try await _ in DockerStatsAdapter(engine: engine).stats("no-such-container") {}
            Issue.record("no error")
        } catch let error as DeskError {
            #expect(error.code == .containerNotFound)
            #expect(error.message.contains("no-such-container"))
        } catch { Issue.record("wrong error \(error)") }
    }

    @Test(.enabled(if: socket != nil)) func S06_allContainersOneTick() async throws {
        let engine = DockerEngine(socketPath: Self.socket!)
        let ids = try await containers(engine, all: false).map(\.id)
        for try await tick in DockerStatsAdapter(engine: engine).all(ids) {
            #expect(tick.count == ids.count)
            #expect(DockerStats.totals(tick).memoryBytes == tick.reduce(0) { $0 + $1.memoryBytes })
            break
        }
    }

    @Test(.enabled(if: socket != nil)) func S10_listAgainstFake() async throws {
        let engine = DockerEngine(socketPath: Self.socket!)
        // The oldest running container: DockerIntegrationTests stops and starts the newest loose one at the same time.
        let running = try #require(try await containers(engine, all: false).last { $0.state == "running" })
        let adapter = DockerArchiveAdapter(engine: engine)
        let root = try await adapter.listDirectory(running.id, path: "/")
        #expect(root.contains { $0.name == "etc" && $0.kind == .directory })
        let etc = try await adapter.listDirectory(running.id, path: "/etc")
        #expect(etc.map(\.name).contains("hostname"))
        let data = try await adapter.readFile(running.id, path: "/etc/hostname", maxBytes: 1000)
        #expect(String(decoding: data, as: UTF8.self) == String(running.id.prefix(12)) + "\n")
        #expect(try await adapter.readFile(running.id, path: "/etc/hostname", maxBytes: 3).count == 3)
        await #expect(throws: DeskError.self) { _ = try await adapter.readFile(running.id, path: "/etc", maxBytes: 10) }
        await #expect(throws: DeskError.self) { _ = try await adapter.listDirectory(running.id, path: "/nope") }
    }
}
