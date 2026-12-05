import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// containers-engine S05 to S16: the container adapter on recorded engine output.
@Suite struct DockerContainersTests {
    typealias Route = (method: String, prefix: String, reply: @Sendable (RecordedRequest) -> ScriptedReply)

    static func containers(_ routes: [Route]) -> (DockerContainers, ScriptedTransport) {
        let transport = ScriptedTransport { request in
            if request.target == "/version" { return ScriptedReply(chunks: [Wire.json(Golden.text("version.json"))]) }
            let path = request.target.replacingOccurrences(of: "/v1.44", with: "")
            for route in routes where route.method == request.method && path.hasPrefix(route.prefix) { return route.reply(request) }
            return ScriptedReply(chunks: [Wire.json(#"{"message":"No such container: \#(path)"}"#, status: 404)])
        }
        return (DockerContainers(engine: DockerEngine(transport: transport)), transport)
    }

    static func ok(_ status: Int = 204) -> @Sendable (RecordedRequest) -> ScriptedReply {
        { _ in ScriptedReply(chunks: [Wire.response(status)]) }
    }

    static var list: Route { ("GET", "/containers/json", { _ in ScriptedReply(chunks: [Wire.json(Golden.text("containers.json"))]) }) }

    /// Requests after the version probe, without the API prefix.
    static func calls(_ transport: ScriptedTransport) -> [String] {
        transport.allRequests.filter { $0.target != "/version" }.map { "\($0.method) \($0.target.replacingOccurrences(of: "/v1.44", with: ""))" }
    }

    @Test func S05_listShowsComposeProjects() async throws {
        let (docker, transport) = Self.containers([Self.list])
        let all = try await docker.containers()
        #expect(Self.calls(transport) == ["GET /containers/json?all=1"])
        #expect(all.map(\.name) == ["shop-web-1", "shop-db-1", "hello", "blog-app-1"])
        #expect(all[0].composeProject == "shop" && all[0].composeService == "web")
        #expect(all[2].composeProject == nil)
        let grouped = ComposeProject.group(all)
        #expect(grouped.projects.map(\.name) == ["blog", "shop"])
        #expect(grouped.projects[1].workingDir == "/work/shop")
        #expect(grouped.loose.map(\.name) == ["hello"])
    }

    @Test func S06_listMapsStatePortsHealthNetworksMounts() async throws {
        let (docker, _) = Self.containers([Self.list])
        let all = try await docker.containers()
        let web = all[0]
        #expect(web.state == .running && web.status == "Up 2 hours")
        #expect(web.ports == [PortBinding(hostIP: "0.0.0.0", hostPort: 8080, containerPort: 80), PortBinding(hostIP: nil, hostPort: nil, containerPort: 443)])
        #expect(web.networks == ["bridge", "shop_default"])
        #expect(web.mounts == [ContainerMount(type: "volume", source: "shop_data", destination: "/data"),
                               ContainerMount(type: "bind", source: "/var/lib/docker/volumes/shop_data/_data".isEmpty ? "" : "/work/shop", destination: "/srv", readOnly: true)])
        #expect(web.created == Date(timeIntervalSince1970: 1_764_900_000))
        #expect(all[1].health == .healthy && all[3].health == .unhealthy && web.health == .none)
        #expect(all[2].state == .exited)
    }

    @Test func S07_inspectAddsDetails() async throws {
        let (docker, transport) = Self.containers([
            ("GET", "/containers/aaaaaaaaaaaa", { _ in ScriptedReply(chunks: [Wire.json(Golden.text("inspect.json"))]) }),
            ("GET", "/containers/cccc", { _ in ScriptedReply(chunks: [Wire.json(Golden.text("inspect-never-ran.json"))]) }),
        ])
        let d = try await docker.inspect("aaaaaaaaaaaa")
        #expect(Self.calls(transport) == ["GET /containers/aaaaaaaaaaaa/json"])
        #expect(d.container.name == "shop-web-1" && d.container.restarts == 2 && d.container.health == .healthy)
        #expect(d.command == ["nginx", "-g", "daemon off;"] && d.entrypoint == ["/docker-entrypoint.sh"] && d.env == ["A=1", "B=2"])
        #expect(d.workingDir == "/" && d.ipAddress == "172.18.0.2" && d.restartPolicy == "unless-stopped")
        #expect(d.container.ports == [PortBinding(hostIP: "0.0.0.0", hostPort: 8080, containerPort: 80)])
        #expect(d.startedAt == Date(timeIntervalSince1970: 1_796_432_401.5) && d.finishedAt == nil && d.exitCode == 0)
        #expect(d.container.composeProject == "shop")
        let never = try await docker.inspect("cccc")
        #expect(never.startedAt == nil && never.finishedAt == nil && never.restartPolicy == "no" && never.container.state == .created)
        await #expect { try await docker.inspect("zzzz") } throws: { ($0 as? DeskError)?.code == .containerNotFound }
    }

    @Test func S08_actionsSendTheMatchingRequest() async throws {
        let (docker, transport) = Self.containers([("POST", "/containers/abc", Self.ok()), ("POST", "/containers/same", Self.ok(304))])
        for action in ContainerAction.allCases { try await docker.perform(action, on: "abc") }
        try await docker.perform(.start, on: "same")
        #expect(Self.calls(transport) == ["start", "stop", "restart", "kill", "pause", "unpause"].map { "POST /containers/abc/\($0)" } + ["POST /containers/same/start"])
    }

    @Test func S09_removeForcesOnlyWhenTold() async throws {
        let (docker, transport) = Self.containers([("DELETE", "/containers/abc", { request in
            request.target.hasSuffix("force=1") ? ScriptedReply(chunks: [Wire.response(204)])
                : ScriptedReply(chunks: [Wire.json(#"{"message":"cannot remove a running container"}"#, status: 409)])
        })])
        try await docker.remove("abc", force: true)
        await #expect { try await docker.remove("abc", force: false) } throws: { ($0 as? DeskError)?.code == .inUse }
        #expect(Self.calls(transport) == ["DELETE /containers/abc?force=1", "DELETE /containers/abc?force=0"])
    }

    @Test func S10_composeProjectActsAsOne() async throws {
        let (docker, transport) = Self.containers([Self.list, ("POST", "/containers/", Self.ok()), ("DELETE", "/containers/", Self.ok())])
        let stopped = try await docker.perform(.stop, project: "shop")
        #expect(stopped == 2)
        let started = try await docker.perform(.start, project: "shop")
        #expect(started == 0)  // both members already run
        let restarted = try await docker.perform(.restart, project: "shop")
        let removed = try await docker.remove(project: "shop", force: true)
        #expect(restarted == 2 && removed == 2)
        let actions = Self.calls(transport).filter { !$0.hasPrefix("GET") }
        #expect(actions == ["POST /containers/bbbbbbbbbbbb2222222222222222222222222222222222222222222222222222/stop",
                            "POST /containers/aaaaaaaaaaaa1111111111111111111111111111111111111111111111111111/stop",
                            "POST /containers/aaaaaaaaaaaa1111111111111111111111111111111111111111111111111111/restart",
                            "POST /containers/bbbbbbbbbbbb2222222222222222222222222222222222222222222222222222/restart",
                            "DELETE /containers/bbbbbbbbbbbb2222222222222222222222222222222222222222222222222222?force=1",
                            "DELETE /containers/aaaaaaaaaaaa1111111111111111111111111111111111111111111111111111?force=1"])
        await #expect { try await docker.perform(.stop, project: "nope") } throws: { ($0 as? DeskError)?.code == .containerNotFound }
    }

    static func logFrames(_ file: String) -> [UInt8] {
        Golden.text(file).split(separator: "\n").reduce(into: [UInt8]()) { out, line in
            let parts = line.split(separator: "|", maxSplits: 1)
            out += Wire.frame(UInt8(parts[0])!, parts[1] + "\n")
        }
    }

    static func collect(_ stream: AsyncThrowingStream<LogLine, any Error>) async throws -> [LogLine] {
        var lines: [LogLine] = []
        for try await line in stream { lines.append(line) }
        return lines
    }

    @Test func S11_multiplexedLogsSplitStreams() async throws {
        let frames = Self.logFrames("logs.txt")
        // Cut the stream in the middle of a frame header and of a line.
        let cut = [Array(frames.prefix(5)), Array(frames[5..<60]), Array(frames.dropFirst(60))]
        let (docker, transport) = Self.containers([("GET", "/containers/abc/logs", { _ in
            ScriptedReply(chunks: [Wire.chunked(cut, headers: ["Content-Type": "application/vnd.docker.multiplexed-stream"])])
        })])
        let lines = try await Self.collect(docker.logs("abc", options: LogOptions(tail: 100, follow: false)))
        #expect(lines.map(\.text) == ["starting", "listening on 8080", "warning: slow disk"])
        #expect(lines.map(\.stream) == [.stdout, .stdout, .stderr])
        #expect(abs(lines[0].time!.timeIntervalSince1970 - 1_796_457_600.1) < 0.001)
        #expect(Self.calls(transport) == ["GET /containers/abc/logs?follow=0&stdout=1&stderr=1&timestamps=1&tail=100"])
    }

    @Test func S12_rawLogsAndOptions() async throws {
        let raw = Array("2026-12-05T08:00:00Z one\r\n2026-12-05T08:00:01Z two".utf8)
        let (docker, transport) = Self.containers([("GET", "/containers/tty/logs", { _ in
            ScriptedReply(chunks: [Wire.response(200, headers: ["Content-Type": "application/vnd.docker.raw-stream"], body: raw)])
        })])
        let since = Date(timeIntervalSince1970: 1_796_457_000)
        let lines = try await Self.collect(docker.logs("tty", options: LogOptions(tail: nil, follow: true, since: since, timestamps: true)))
        #expect(lines.map(\.text) == ["one", "two"] && lines.allSatisfy { $0.stream == .stdout && $0.time != nil })
        #expect(Self.calls(transport) == ["GET /containers/tty/logs?follow=1&stdout=1&stderr=1&timestamps=1&tail=all&since=1796457000.000000000"])
        // Without timestamps the text is kept whole.
        let plain = try await Self.collect(docker.logs("tty", options: LogOptions(tail: 5, follow: false, timestamps: false)))
        #expect(plain.first?.text == "2026-12-05T08:00:00Z one" && plain.first?.time == nil)
        // A missing container fails the stream with the engine's words.
        await #expect { try await Self.collect(docker.logs("gone", options: LogOptions())) } throws: { ($0 as? DeskError)?.code == .containerNotFound }
    }

    @Test func S13_stoppingTheReaderClosesTheConnection() async throws {
        let (docker, transport) = Self.containers([("GET", "/containers/abc/logs", { _ in
            ScriptedReply(chunks: [Wire.chunked([Wire.frame(1, "2026-12-05T08:00:00Z hi\n")], headers: ["Content-Type": "application/vnd.docker.multiplexed-stream"]).dropLast(5).map { $0 }], hold: true)
        })])
        let task = Task { () -> Int in
            var count = 0
            for try await _ in docker.logs("abc", options: LogOptions()) { count += 1; break }
            return count
        }
        #expect(try await task.value == 1)
        for _ in 0..<100 where transport.closedCount < 2 { try await Task.sleep(for: .milliseconds(20)) }
        #expect(transport.closedCount >= 2)  // the version probe and the log connection
    }

    @Test func S14_eventsArriveAsTheyHappen() async throws {
        let (docker, _) = Self.containers([("GET", "/events", { _ in
            ScriptedReply(chunks: [Wire.response(200, headers: ["Content-Type": "application/json"], body: Golden.data("events.ndjson"))])
        })])
        var events: [ContainerEvent] = []
        for try await event in docker.events() { events.append(event) }
        #expect(events.map(\.action) == ["start", "exec_start: sh", "pull"])
        #expect(events.map(\.type) == ["container", "container", "image"])
        #expect(events[0].id == "aaaa" && abs(events[0].time.timeIntervalSince1970 - 1_796_457_600.123) < 0.001)
        #expect(events[1].time == Date(timeIntervalSince1970: 1_796_457_601))
    }

    static func execEngine(hold: Bool = true, exec: [UInt8] = Array("$ ".utf8)) -> (DockerContainers, ScriptedTransport) {
        containers([
            ("POST", "/containers/abc/exec", { _ in ScriptedReply(chunks: [Wire.json(#"{"Id":"exec1"}"#, status: 201)]) }),
            ("POST", "/exec/exec1/start", { _ in
                ScriptedReply(chunks: [Array("HTTP/1.1 101 UPGRADED\r\nContent-Type: application/vnd.docker.raw-stream\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n".utf8) + exec,
                                       Array("hello\r\n".utf8)], hold: hold)
            }),
            ("POST", "/exec/exec1/resize", Self.ok(200)),
            ("GET", "/exec/exec1/json", { _ in ScriptedReply(chunks: [Wire.json(#"{"Running":false,"ExitCode":3}"#)]) }),
        ])
    }

    @Test func S15_execSessionIsATerminal() async throws {
        let (docker, transport) = Self.execEngine()
        let session = try await docker.exec("abc", command: ["/bin/sh"], size: TerminalSize(columns: 100, rows: 30))
        let create = transport.allRequests.first { $0.target.hasSuffix("/containers/abc/exec") }
        #expect(create?.text.contains(#""Cmd":["\/bin\/sh"]"#) == true || create?.text.contains(#""Cmd":["/bin/sh"]"#) == true)
        #expect(create?.text.contains(#""ConsoleSize":[30,100]"#) == true && create?.text.contains(#""Tty":true"#) == true)
        var received: [UInt8] = []
        for try await bytes in session.output {
            received += bytes
            if received.count >= 9 { break }
        }
        #expect(String(decoding: received, as: UTF8.self) == "$ hello\r\n")
        try await session.write(Array("ls\n".utf8))
        #expect(transport.written.withLock { $0 } == [Array("ls\n".utf8)])
        await session.close()
    }

    @Test func S16_resizeAndExitCode() async throws {
        let (docker, transport) = Self.execEngine()
        let session = try await docker.exec("abc", command: ["sh"], size: TerminalSize())
        try await session.resize(TerminalSize(columns: 120, rows: 40))
        #expect(Self.calls(transport).contains("POST /exec/exec1/resize?h=40&w=120"))
        #expect(await session.exitCode() == 3)
        await session.close()
        // While it runs there is no exit code.
        let running = Self.containers([
            ("POST", "/containers/abc/exec", { _ in ScriptedReply(chunks: [Wire.json(#"{"Id":"exec1"}"#, status: 201)]) }),
            ("POST", "/exec/exec1/start", { _ in ScriptedReply(chunks: [Array("HTTP/1.1 101 UPGRADED\r\n\r\n".utf8)], hold: true) }),
            ("GET", "/exec/exec1/json", { _ in ScriptedReply(chunks: [Wire.json(#"{"Running":true,"ExitCode":0}"#)]) }),
        ]).0
        let live = try await running.exec("abc", command: ["sh"], size: TerminalSize())
        #expect(await live.exitCode() == nil)
        await live.close()
    }
}
