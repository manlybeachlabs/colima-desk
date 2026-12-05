import Darwin
import Foundation
import Testing
@testable import FakeDockerEngine

/// Streams: logs (multiplexed, follow), events, stats, exec (hijacked), archive.
@Suite(.timeLimit(.minutes(1))) struct EngineStreamTests {
    struct Frame { var stream: UInt8; var text: String }

    static func frames(_ data: Data) -> [Frame] {
        var out: [Frame] = []
        var i = data.startIndex
        while data.distance(from: i, to: data.endIndex) >= 8 {
            let size = data[i + 4..<i + 8].reduce(0) { $0 << 8 | Int($1) }
            let start = i + 8
            guard data.distance(from: start, to: data.endIndex) >= size else { break }
            out.append(Frame(stream: data[i], text: String(decoding: data[start..<start + size], as: UTF8.self)))
            i = start + size
        }
        return out
    }

    @Test func logsAreMultiplexedWithTimestampsAndTail() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let r = e.get("/v1.47/containers/\(id)/logs?stdout=1&stderr=1&timestamps=1&tail=5")
        #expect(r.status == 200)
        #expect(r.headers["content-type"] == "application/vnd.docker.multiplexed-stream")
        let f = Self.frames(r.body)
        #expect(f.count == 5)
        #expect(f.allSatisfy { $0.text.hasSuffix("\n") && $0.text.range(of: #"^\d{4}-\d\d-\d\dT[\d:.]+Z "#, options: .regularExpression) != nil })
        let outOnly = Self.frames(e.get("/v1.47/containers/\(id)/logs?stdout=1").body)
        #expect(outOnly.allSatisfy { $0.stream == 1 })
        #expect(e.get("/v1.47/containers/\(id)/logs").status == 400)
    }

    @Test func logsFollowDeliversNewLines() throws {
        let e = try TestEngine(.compose3, fixedClock: false)
        let id = e.world.containers[0].id
        let fd = RawClient.connect(e.socket)
        defer { close(fd) }
        RawClient.send(fd, "GET", "/v1.47/containers/\(id)/logs?stdout=1&stderr=1&follow=1&tail=0")
        usleep(200_000)
        e.world.tickLogs()
        e.world.tickLogs()
        let raw = RawClient.readAll(fd, timeout: 600)
        let r = RawClient.parse(raw)
        #expect(r.status == 200)
        #expect(Self.frames(r.body).count >= 2)
    }

    @Test func eventsStreamShowsLifecycle() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let fd = RawClient.connect(e.socket)
        defer { close(fd) }
        RawClient.send(fd, "GET", "/v1.47/events?filters=" + #"{"type":["container"]}"#.addingPercentEncoding(withAllowedCharacters: .alphanumerics)!)
        usleep(150_000)
        _ = e.post("/v1.47/containers/\(id)/stop")
        _ = e.post("/v1.47/containers/\(id)/start")
        let r = RawClient.parse(RawClient.readAll(fd, timeout: 700))
        let events = r.text.split(whereSeparator: \.isNewline).compactMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
        #expect(events.map { $0["Action"] as? String } == ["kill", "die", "stop", "start"])
        #expect(events.allSatisfy { ($0["Actor"] as? [String: Any])?["ID"] as? String == id && $0["Type"] as? String == "container" })
        #expect((events.first?["Actor"] as? [String: Any])?["Attributes"] is [String: Any])
    }

    @Test func statsStreamAndOneShot() throws {
        let e = try TestEngine(.compose3, tick: 0.05)
        let id = e.world.containers[0].id
        let one = e.get("/v1.47/containers/\(id)/stats?stream=false")
        let j = one.json as? [String: Any]
        #expect(j?["cpu_stats"] != nil && j?["memory_stats"] != nil && j?["networks"] != nil)
        let fd = RawClient.connect(e.socket)
        defer { close(fd) }
        RawClient.send(fd, "GET", "/v1.47/containers/\(id)/stats")
        let r = RawClient.parse(RawClient.readAll(fd, timeout: 400))
        #expect(r.text.split(whereSeparator: \.isNewline).count >= 3)
    }

    @Test func archiveReturnsTarWithPathStat() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let r = e.get("/v1.47/containers/\(id)/archive?path=/app")
        #expect(r.status == 200 && r.headers["content-type"] == "application/x-tar")
        let stat = Data(base64Encoded: r.headers["x-docker-container-path-stat"] ?? "").flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        #expect(stat?["name"] as? String == "app")
        let names = tarNames(r.body)
        #expect(names.contains("app/") && names.contains("app/index.html") && names.contains("app/config.json"))
        let file = e.get("/v1.47/containers/\(id)/archive?path=/etc/hostname")
        #expect(tarNames(file.body) == ["hostname"])
        #expect(e.get("/v1.47/containers/\(id)/archive?path=/nope").status == 404)
        #expect(RawClient.request(e.socket, "HEAD", "/v1.47/containers/\(id)/archive?path=/app").status == 200)
    }

    /// m3-rev-2-09: a folder's archive has each symbolic link once.
    @Test func archiveOfTheRootListsEachLinkOnce() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let names = tarNames(e.get("/v1.47/containers/\(id)/archive?path=/").body)
        #expect(names.filter { $0 == "bin" }.count == 1, "\(names)")
        #expect(Set(names).count == names.count, "\(names)")
    }

    /// b-rev-2-09: a link is archived as the link, and followed only when the path ends in `/.` (as dockerd does).
    @Test func archiveOfASymlinkIsTheLinkUnlessThePathEndsInADot() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let link = e.get("/v1.47/containers/\(id)/archive?path=/bin")
        let stat = Data(base64Encoded: link.headers["x-docker-container-path-stat"] ?? "").flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        #expect(stat?["linkTarget"] as? String == "usr/bin")
        #expect(tarNames(link.body) == ["bin"])
        #expect(link.body.count > 512 && link.body[156] == UInt8(ascii: "2"))
        let followed = e.get("/v1.47/containers/\(id)/archive?path=/bin/.")
        #expect(tarNames(followed.body).contains("bin/env"))
    }

    func tarNames(_ data: Data) -> [String] {
        var names: [String] = []
        var i = data.startIndex
        while data.distance(from: i, to: data.endIndex) >= 512 {
            let header = data[i..<i + 512]
            if header.allSatisfy({ $0 == 0 }) { break }
            let name = String(decoding: header.prefix(100).prefix { $0 != 0 }, as: UTF8.self)
            let sizeText = String(decoding: header[i + 124..<i + 136].prefix { $0 != 0 }, as: UTF8.self)
            let size = Int(sizeText, radix: 8) ?? 0
            names.append(name)
            i += 512 + ((size + 511) / 512) * 512
        }
        return names
    }

    // MARK: exec

    func startExec(_ e: TestEngine, container: String, cmd: [String], tty: Bool) -> (fd: Int32, execID: String) {
        let created = e.post("/v1.47/containers/\(container)/exec", ["AttachStdin": true, "AttachStdout": true, "AttachStderr": true, "Tty": tty, "Cmd": cmd])
        #expect(created.status == 201)
        let id = (created.json as? [String: Any])?["Id"] as? String ?? ""
        let fd = RawClient.connect(e.socket)
        RawClient.send(fd, "POST", "/v1.47/exec/\(id)/start", body: FakeJSON.data(["Detach": false, "Tty": tty]),
                       headers: ["Content-Type": "application/json", "Connection": "Upgrade", "Upgrade": "tcp"])
        return (fd, id)
    }

    @Test func execTtyShellEchoesLsCatAndExits() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let (fd, execID) = startExec(e, container: id, cmd: ["/bin/sh"], tty: true)
        defer { close(fd) }
        usleep(150_000)
        let script = "echo hello world\nls /app\ncat /app/config.json\nexit 3\n"
        _ = script.withCString { write(fd, $0, strlen($0)) }
        let raw = RawClient.readAll(fd, timeout: 1500)
        let text = String(decoding: raw, as: UTF8.self)
        #expect(text.hasPrefix("HTTP/1.1 101"))
        #expect(text.contains("hello world\r\n"))
        #expect(text.contains("config.json\r\nindex.html"))
        #expect(text.contains("\"debug\":false"))
        let state = e.get("/v1.47/exec/\(execID)/json").json as? [String: Any]
        #expect(state?["Running"] as? Bool == false)
        #expect(state?["ExitCode"] as? Int == 3)
    }

    @Test func execNonTtyCommandIsMultiplexed() throws {
        let e = try TestEngine(.compose3)
        let (fd, _) = startExec(e, container: e.world.containers[0].id, cmd: ["sh", "-c", "echo out; cat /missing"], tty: false)
        defer { close(fd) }
        let raw = RawClient.readAll(fd, timeout: 1500)
        let bodyStart = raw.range(of: Data("\r\n\r\n".utf8))!.upperBound
        let frames = Self.frames(raw[bodyStart...])
        #expect(frames.contains { $0.stream == 1 && $0.text == "out\n" })
        #expect(frames.contains { $0.stream == 2 && $0.text.contains("cat: can't open '/missing'") })
    }

    @Test func execResizeAndErrors() throws {
        let e = try TestEngine(.compose3)
        let id = e.world.containers[0].id
        let created = e.post("/v1.47/containers/\(id)/exec", ["Cmd": ["sh"], "Tty": true])
        let execID = (created.json as? [String: Any])?["Id"] as? String ?? ""
        #expect(e.post("/v1.47/exec/\(execID)/resize?h=40&w=120").status == 200)
        #expect(e.world.exec(execID)?.width == 120 && e.world.exec(execID)?.height == 40)
        _ = e.post("/v1.47/containers/\(id)/stop")
        #expect(e.post("/v1.47/containers/\(id)/exec", ["Cmd": ["sh"]]).status == 409)
        #expect(e.post("/v1.47/exec/none/resize?h=1&w=1").status == 404)
    }
}
