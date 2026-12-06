import Foundation
#if canImport(Darwin)
import Darwin
#endif

/// A parsed HTTP/1.1 request.
public struct FakeHTTPRequest {
    public var method: String
    public var target: String
    public var path: String
    public var query: [String: String]
    public var headers: [String: String]
    public var body: [UInt8]

    public func flag(_ name: String, default def: Bool = false) -> Bool {
        guard let v = query[name] else { return def }
        return v == "1" || v.lowercased() == "true"
    }
}

/// One accepted connection with helpers to answer and stream.
public final class FakeConnection: @unchecked Sendable {
    public let fd: Int32
    var buffer: [UInt8] = []
    var closed = false
    var serverHeaders: [(String, String)] = []

    init(fd: Int32) { self.fd = fd }

    // MARK: Reading

    func fill() -> Bool {
        var chunk = [UInt8](repeating: 0, count: 16384)
        let n = read(fd, &chunk, chunk.count)
        if n <= 0 { closed = true; return false }
        buffer += chunk[0..<n]
        return true
    }

    func readRequest() -> FakeHTTPRequest? {
        let sep: [UInt8] = [13, 10, 13, 10]
        var headEnd: Int?
        while headEnd == nil {
            if let r = buffer.firstRange(of: sep) { headEnd = r.upperBound; break }
            if !fill() { return nil }
        }
        let head = String(decoding: buffer[0..<(headEnd! - 4)], as: UTF8.self)
        buffer.removeSubrange(0..<headEnd!)
        let lines = head.components(separatedBy: "\r\n")
        let parts = lines[0].split(separator: " ", maxSplits: 2).map(String.init)
        guard parts.count >= 2 else { return nil }
        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            guard let colon = line.firstIndex(of: ":") else { continue }
            headers[line[..<colon].lowercased()] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
        }
        var body: [UInt8] = []
        if headers["transfer-encoding"]?.lowercased().contains("chunked") == true {
            while true {
                while buffer.firstRange(of: [13, 10]) == nil { if !fill() { return nil } }
                let r = buffer.firstRange(of: [13, 10])!
                let sizeText = String(decoding: buffer[0..<r.lowerBound], as: UTF8.self)
                buffer.removeSubrange(0..<r.upperBound)
                let size = Int(sizeText.split(separator: ";")[0], radix: 16) ?? 0
                while buffer.count < size + 2 { if !fill() { return nil } }
                body += buffer[0..<size]
                buffer.removeSubrange(0..<(size + 2))
                if size == 0 { break }
            }
        } else if let len = headers["content-length"].flatMap(Int.init), len > 0 {
            while buffer.count < len { if !fill() { return nil } }
            body = Array(buffer[0..<len])
            buffer.removeSubrange(0..<len)
        }
        let target = parts[1]
        let comps = URLComponents(string: "http://x" + target)
        var query: [String: String] = [:]
        for item in comps?.queryItems ?? [] { query[item.name] = item.value ?? "" }
        let path = comps?.percentEncodedPath.removingPercentEncoding ?? target
        return FakeHTTPRequest(method: parts[0], target: target, path: path, query: query, headers: headers, body: body)
    }

    // MARK: Writing

    @discardableResult
    public func write(_ bytes: [UInt8]) -> Bool {
        if closed { return false }
        var offset = 0
        while offset < bytes.count {
            let n = bytes[offset...].withUnsafeBytes { Darwin.write(fd, $0.baseAddress, $0.count) }
            if n <= 0 { closed = true; return false }
            offset += n
        }
        return true
    }

    @discardableResult
    public func write(_ data: Data) -> Bool { write([UInt8](data)) }

    @discardableResult
    public func write(_ text: String) -> Bool { write([UInt8](text.utf8)) }

    static let reasons: [Int: String] = [
        101: "UPGRADED", 200: "OK", 201: "Created", 204: "No Content", 304: "Not Modified", 400: "Bad Request",
        403: "Forbidden", 404: "Not Found", 409: "Conflict", 500: "Internal Server Error", 501: "Not Implemented",
    ]

    func headBlock(status: Int, headers: [(String, String)]) -> String {
        var s = "HTTP/1.1 \(status) \(Self.reasons[status] ?? "Status")\r\n"
        for (k, v) in serverHeaders + headers { s += "\(k): \(v)\r\n" }
        return s + "\r\n"
    }

    /// A complete response with a body.
    public func respond(_ status: Int, contentType: String = "application/json", body: Data = Data(), headers: [(String, String)] = [], head: Bool = false) {
        var h = headers
        if status != 204 && status != 304 { h.insert(("Content-Type", contentType), at: 0) }
        h.append(("Content-Length", String(body.count)))
        write(headBlock(status: status, headers: h))
        if !head { write(body) }
    }

    public func respondJSON(_ status: Int, _ value: Any, headers: [(String, String)] = [], head: Bool = false) {
        respond(status, body: FakeJSON.data(value), headers: headers, head: head)
    }

    public func respondError(_ status: Int, _ message: String) {
        respondJSON(status, ["message": message])
    }

    public func startChunked(_ status: Int = 200, contentType: String, headers: [(String, String)] = []) {
        write(headBlock(status: status, headers: [("Content-Type", contentType), ("Transfer-Encoding", "chunked")] + headers))
    }

    @discardableResult
    public func chunk(_ bytes: [UInt8]) -> Bool {
        if bytes.isEmpty { return !closed }
        return write(Array("\(String(bytes.count, radix: 16))\r\n".utf8) + bytes + [13, 10])
    }

    @discardableResult
    public func chunk(_ data: Data) -> Bool { chunk([UInt8](data)) }

    public func endChunked() { write("0\r\n\r\n") }

    /// Switches to the raw stream after `101 UPGRADED`.
    public func hijack(contentType: String) {
        write(headBlock(status: 101, headers: [("Content-Type", contentType), ("Connection", "Upgrade"), ("Upgrade", "tcp")]))
    }

    /// Sleeps up to `timeoutMs`. Returns true if the peer closed the connection meanwhile.
    public func peerClosed(waitingMs timeoutMs: Int32) -> Bool {
        if closed { return true }
        if !buffer.isEmpty { return false }
        var p = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
        let r = poll(&p, 1, timeoutMs)
        if r <= 0 { return false }
        if p.revents & Int16(POLLHUP | POLLERR | POLLNVAL) != 0 { closed = true; return true }
        var probe: UInt8 = 0
        let n = recv(fd, &probe, 1, MSG_PEEK)
        if n == 0 { closed = true; return true }
        return false
    }

    /// Reads raw bytes (for hijacked streams). Nil at end of stream; empty after timeout.
    public func readRaw(timeoutMs: Int32) -> [UInt8]? {
        if !buffer.isEmpty { let b = buffer; buffer = []; return b }
        if closed { return nil }
        var p = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
        let r = poll(&p, 1, timeoutMs)
        if r == 0 { return [] }
        var chunk = [UInt8](repeating: 0, count: 4096)
        let n = read(fd, &chunk, chunk.count)
        if n <= 0 { closed = true; return nil }
        return Array(chunk[0..<n])
    }

    func close() {
        shutdown(fd, SHUT_RDWR)
        Darwin.close(fd)
        closed = true
    }
}

public enum FakeJSON {
    public static func data(_ value: Any, pretty: Bool = false) -> Data {
        var options: JSONSerialization.WritingOptions = [.sortedKeys, .withoutEscapingSlashes, .fragmentsAllowed]
        if pretty { options.insert(.prettyPrinted) }
        return (try? JSONSerialization.data(withJSONObject: value, options: options)) ?? Data("null".utf8)
    }

    public static func parse(_ bytes: [UInt8]) -> [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(bytes))) as? [String: Any] ?? [:]
    }
}

/// HTTP/1.1 server on a unix socket. One thread per connection.
public final class FakeUnixHTTPServer: @unchecked Sendable {
    public typealias Handler = @Sendable (FakeHTTPRequest, FakeConnection) -> Bool

    public let socketPath: String
    private var listenFD: Int32 = -1
    private let handler: Handler
    private let serverHeaders: [(String, String)]
    private var stopped = false
    private let activityLock = NSLock()
    private var activeCount = 0
    private var lastTouch = Date()

    /// True while a connection is open or one was handled within `seconds`.
    public func isActive(within seconds: TimeInterval) -> Bool {
        activityLock.lock(); defer { activityLock.unlock() }
        return activeCount > 0 || Date().timeIntervalSince(lastTouch) < seconds
    }

    private func touch(_ delta: Int) {
        activityLock.lock(); activeCount += delta; lastTouch = Date(); activityLock.unlock()
    }

    public init(socketPath: String, serverHeaders: [(String, String)] = [], handler: @escaping Handler) {
        self.socketPath = socketPath
        self.serverHeaders = serverHeaders
        self.handler = handler
    }

    public func start() throws {
        signal(SIGPIPE, SIG_IGN)
        unlink(socketPath)
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw NSError(domain: "FakeDockerEngine", code: 1, userInfo: [NSLocalizedDescriptionKey: "socket() failed"]) }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(socketPath.utf8CString)
        guard pathBytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            Darwin.close(fd)
            throw NSError(domain: "FakeDockerEngine", code: 2, userInfo: [NSLocalizedDescriptionKey: "socket path too long: \(socketPath)"])
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            for (i, b) in pathBytes.enumerated() { raw[i] = UInt8(bitPattern: b) }
        }
        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let bound = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, size) }
        }
        guard bound == 0, listen(fd, 64) == 0 else {
            let err = String(cString: strerror(errno))
            Darwin.close(fd)
            throw NSError(domain: "FakeDockerEngine", code: 3, userInfo: [NSLocalizedDescriptionKey: "bind/listen \(socketPath): \(err)"])
        }
        chmod(socketPath, 0o600)
        listenFD = fd
        let thread = Thread { [self] in acceptLoop() }
        thread.name = "fake-dockerd-accept"
        thread.start()
    }

    public func stop() {
        stopped = true
        if listenFD >= 0 { shutdown(listenFD, SHUT_RDWR); Darwin.close(listenFD); listenFD = -1 }
        unlink(socketPath)
    }

    /// Until this moment every connection is closed unanswered (Docker still warming up after the machine says running; T12's gap).
    public var warmUntil: Date?

    private func acceptLoop() {
        while !stopped {
            let fd = accept(listenFD, nil, nil)
            if fd < 0 { if stopped || errno != EINTR { break } else { continue } }
            if let until = warmUntil, Date() < until { Darwin.close(fd); continue }
            var one: Int32 = 1
            setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
            let conn = FakeConnection(fd: fd)
            conn.serverHeaders = serverHeaders
            touch(1)
            let thread = Thread { [handler, self] in
                defer { touch(-1) }
                while let request = conn.readRequest() {
                    let keep = handler(request, conn)
                    if !keep || conn.closed || request.headers["connection"]?.lowercased() == "close" { break }
                }
                conn.close()
            }
            thread.start()
        }
    }
}
