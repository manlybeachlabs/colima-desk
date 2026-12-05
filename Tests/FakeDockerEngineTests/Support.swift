import Darwin
import Foundation
import Testing
@testable import FakeDockerEngine

let fixedNow = Date(timeIntervalSince1970: 1_796_460_000) // 2026-12-05T08:40:00Z

enum TestPaths {
    static let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    static var binDir: URL {
        if let d = ProcessInfo.processInfo.environment["FAKE_BIN_DIR"] { return URL(fileURLWithPath: d) }
        return root.appendingPathComponent(".build/debug")
    }
    static func tool(_ name: String) -> String { binDir.appendingPathComponent(name).path }
    static let golden = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("Golden")
}

func shortID() -> String { String(UUID().uuidString.prefix(8)).lowercased() }

struct RawResponse {
    var status: Int
    var headers: [String: String]
    var body: Data
    var json: Any { (try? JSONSerialization.jsonObject(with: body, options: [.fragmentsAllowed])) ?? NSNull() }
    var text: String { String(decoding: body, as: UTF8.self) }
}

/// A blocking HTTP/1.1 client over a unix socket (one connection per request).
enum RawClient {
    static func connect(_ path: String) -> Int32 {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8CString)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in for (i, b) in bytes.enumerated() { raw[i] = UInt8(bitPattern: b) } }
        let r = withUnsafePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) } }
        precondition(r == 0, "connect failed: \(String(cString: strerror(errno)))")
        return fd
    }

    static func send(_ fd: Int32, _ method: String, _ target: String, body: Data = Data(), headers: [String: String] = [:]) {
        var head = "\(method) \(target) HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n"
        for (k, v) in headers { head += "\(k): \(v)\r\n" }
        if !body.isEmpty { head += "Content-Length: \(body.count)\r\n" }
        head += "\r\n"
        let data = Data(head.utf8) + body
        _ = data.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) }
    }

    /// Reads until the peer closes or `timeout` ms have passed in total (streams that never end must not hang a test).
    static func readAll(_ fd: Int32, timeout: Int32 = 5000) -> Data {
        var out = Data()
        var buf = [UInt8](repeating: 0, count: 65536)
        let deadline = Date().addingTimeInterval(Double(timeout) / 1000)
        while true {
            let left = Int32(max(0, deadline.timeIntervalSinceNow * 1000))
            if left == 0 { break }
            var p = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            if poll(&p, 1, left) <= 0 { break }
            let n = read(fd, &buf, buf.count)
            if n <= 0 { break }
            out.append(contentsOf: buf[0..<n])
        }
        return out
    }

    static func parse(_ raw: Data) -> RawResponse {
        let sep = Data("\r\n\r\n".utf8)
        guard let r = raw.range(of: sep) else { return RawResponse(status: 0, headers: [:], body: raw) }
        let head = String(decoding: raw[..<r.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
        let status = Int(head[0].split(separator: " ")[1]) ?? 0
        var headers: [String: String] = [:]
        for l in head.dropFirst() { if let c = l.firstIndex(of: ":") { headers[l[..<c].lowercased()] = l[l.index(after: c)...].trimmingCharacters(in: .whitespaces) } }
        var body = Data(raw[r.upperBound...])
        if headers["transfer-encoding"] == "chunked" {
            var decoded = Data()
            var rest = body
            while let nl = rest.range(of: Data("\r\n".utf8)) {
                let size = Int(String(decoding: rest[..<nl.lowerBound], as: UTF8.self), radix: 16) ?? 0
                rest = Data(rest[nl.upperBound...])
                if size == 0 { break }
                decoded.append(rest.prefix(size))
                rest = Data(rest.dropFirst(size + 2))
            }
            body = decoded
        }
        return RawResponse(status: status, headers: headers, body: body)
    }

    static func request(_ path: String, _ method: String, _ target: String, body: Any? = nil, timeout: Int32 = 5000) -> RawResponse {
        let fd = connect(path)
        defer { close(fd) }
        var data = Data()
        var headers: [String: String] = [:]
        if let body { data = FakeJSON.data(body); headers["Content-Type"] = "application/json" }
        send(fd, method, target, body: data, headers: headers)
        return parse(readAll(fd, timeout: timeout))
    }
}

/// A fake engine on a private socket with a fixed clock and no ticker.
final class TestEngine {
    let server: FakeDockerServer
    let world: FakeWorld
    let socket: String

    init(_ scenario: FakeScenario, machine: MachineInfo = MachineInfo(), fixedClock: Bool = true, tick: TimeInterval = 0.05, ticker: Bool = false) throws {
        socket = "/tmp/dkt-\(shortID()).sock"
        world = FakeWorld(scenario: scenario, machine: machine, now: fixedClock ? { fixedNow } : { Date() })
        server = FakeDockerServer(socketPath: socket, world: world, tickInterval: tick, runTicker: ticker)
        try server.start()
    }

    deinit { server.stop() }

    func get(_ target: String) -> RawResponse { RawClient.request(socket, "GET", target) }
    func post(_ target: String, _ body: Any? = nil) -> RawResponse { RawClient.request(socket, "POST", target, body: body) }
    func delete(_ target: String) -> RawResponse { RawClient.request(socket, "DELETE", target) }
}

/// Compares JSON with `Golden/<name>.json`. `UPDATE_GOLDEN=1` rewrites the files.
func expectGolden(_ name: String, _ response: RawResponse, status: Int = 200, sourceLocation: SourceLocation = #_sourceLocation) {
    #expect(response.status == status, "status of \(name)", sourceLocation: sourceLocation)
    let value = response.json
    let pretty = FakeJSON.data(value, pretty: true)
    let url = TestPaths.golden.appendingPathComponent(name + ".json")
    if ProcessInfo.processInfo.environment["UPDATE_GOLDEN"] == "1" {
        try? (pretty + Data("\n".utf8)).write(to: url)
        return
    }
    guard let expected = try? Data(contentsOf: url) else {
        Issue.record("missing golden file \(name).json (run with UPDATE_GOLDEN=1)", sourceLocation: sourceLocation)
        return
    }
    let a = (try? JSONSerialization.jsonObject(with: expected, options: .fragmentsAllowed)) as? NSObject
    let b = value as? NSObject
    #expect(a == b, "\(name).json differs from the engine answer", sourceLocation: sourceLocation)
}

struct ProcessResult { var code: Int32; var out: String; var err: String }

@discardableResult
func runProcess(_ exe: String, _ args: [String], env: [String: String], stdin: String? = nil, timeout: TimeInterval = 20) -> ProcessResult {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: exe)
    p.arguments = args
    var e = ProcessInfo.processInfo.environment
    for k in ["COLIMA_HOME", "DOCKER_CONFIG", "KUBECONFIG", "FAKE_COLIMA_FAIL", "FAKE_COLIMA_SPEED", "FAKE_DOCKER_SCENARIO", "FAKE_KUBE_SCENARIO", "FAKE_COLIMA_SCENARIO"] { e.removeValue(forKey: k) }
    for (k, v) in env { e[k] = v }
    p.environment = e
    // Files, not pipes: a pipe write end leaked into a sibling process would hold back the EOF forever.
    let tmp = "/tmp/dkt-run-\(shortID())"
    try? FileManager.default.createDirectory(atPath: tmp, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: tmp) }
    FileManager.default.createFile(atPath: tmp + "/in", contents: Data((stdin ?? "").utf8))
    FileManager.default.createFile(atPath: tmp + "/out", contents: nil)
    FileManager.default.createFile(atPath: tmp + "/err", contents: nil)
    p.standardInput = FileHandle(forReadingAtPath: tmp + "/in")
    p.standardOutput = FileHandle(forWritingAtPath: tmp + "/out")
    p.standardError = FileHandle(forWritingAtPath: tmp + "/err")
    do { try p.run() } catch {
        Issue.record("cannot start \(exe): \(error)")
        return ProcessResult(code: -1, out: "", err: "")
    }
    let deadline = Date().addingTimeInterval(timeout)
    while p.isRunning && Date() < deadline { usleep(20_000) }
    if p.isRunning {
        Issue.record("\(exe) \(args.joined(separator: " ")) did not finish within \(Int(timeout)) s")
        p.terminate()
    }
    p.waitUntilExit()
    let outData = FileManager.default.contents(atPath: tmp + "/out") ?? Data()
    let errData = FileManager.default.contents(atPath: tmp + "/err") ?? Data()
    return ProcessResult(code: p.terminationStatus, out: String(decoding: outData, as: UTF8.self), err: String(decoding: errData, as: UTF8.self))
}

/// A private fake environment folder for CLI tests; stops daemons and removes the folder on exit.
final class FakeEnv {
    let id: String
    let dir: String
    var env: [String: String]

    deinit { cleanup() }

    init(scenario: String, extra: [String: String] = [:]) {
        let id = shortID()
        self.id = id
        let dir = "/tmp/dkt-\(id)"
        self.dir = dir
        try? FileManager.default.createDirectory(atPath: dir + "/colima", withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(atPath: dir + "/docker", withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(atPath: dir + "/kube", withIntermediateDirectories: true)
        env = ["COLIMA_HOME": dir + "/colima", "DOCKER_CONFIG": dir + "/docker", "KUBECONFIG": dir + "/kube/config",
               "FAKE_DOCKER_SCENARIO": scenario, "FAKE_COLIMA_SPEED": "fast", "FAKE_DOCKERD_PATH": TestPaths.tool("fake-dockerd")]
        for (k, v) in extra { env[k] = v }
    }

    func colima(_ args: String..., stdin: String? = nil, extra: [String: String] = [:]) -> ProcessResult {
        runProcess(TestPaths.tool("fake-colima"), args, env: env.merging(extra) { $1 }, stdin: stdin)
    }

    func kubectl(_ args: String...) -> ProcessResult {
        runProcess(TestPaths.tool("fake-kubectl"), args, env: env)
    }

    func cleanup() {
        // Stop daemons by pid file, then remove the folder.
        if let profiles = try? FileManager.default.contentsOfDirectory(atPath: dir + "/colima") {
            for p in profiles {
                if let t = try? String(contentsOfFile: "\(dir)/colima/\(p)/dockerd.pid", encoding: .utf8), let pid = Int32(t.trimmingCharacters(in: .whitespacesAndNewlines)) {
                    kill(pid, SIGTERM)
                }
            }
        }
        usleep(200_000)
        try? FileManager.default.removeItem(atPath: dir)
    }
}
