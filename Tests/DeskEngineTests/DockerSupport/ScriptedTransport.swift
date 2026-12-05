import Foundation
import Synchronization
@testable import DeskEngine

/// One request as the engine saw it.
struct RecordedRequest: Sendable {
    var method: String
    var target: String
    var body: [UInt8]
    var text: String { String(decoding: body, as: UTF8.self) }
}

/// What the scripted engine answers: raw chunks (as separate reads), and whether the connection stays open afterwards.
struct ScriptedReply: Sendable {
    var chunks: [[UInt8]]
    var hold = false
}

/// An in-memory engine: a handler answers each request with bytes. Records requests, written bytes and closed connections.
final class ScriptedTransport: ByteStreamTransport {
    typealias Handler = @Sendable (RecordedRequest) -> ScriptedReply
    private let handler: Handler
    let requests = Mutex<[RecordedRequest]>([])
    let written = Mutex<[[UInt8]]>([])
    let closed = Mutex<Int>(0)
    let opened = Mutex<Int>(0)

    init(_ handler: @escaping Handler) { self.handler = handler }

    func connect() async throws -> any ByteStreamConnection {
        opened.withLock { $0 += 1 }
        return ScriptedConnection(owner: self)
    }

    var allRequests: [RecordedRequest] { requests.withLock { $0 } }
    var closedCount: Int { closed.withLock { $0 } }

    fileprivate func answer(_ request: RecordedRequest) -> ScriptedReply {
        requests.withLock { $0.append(request) }
        return handler(request)
    }
}

private final class ScriptedConnection: ByteStreamConnection {
    let owner: ScriptedTransport
    let state = Mutex<(buffer: [UInt8], reply: ScriptedReply?, index: Int, isClosed: Bool)>(([], nil, 0, false))

    init(owner: ScriptedTransport) { self.owner = owner }

    func send(_ bytes: [UInt8]) async throws {
        let replyNeeded = state.withLock { $0.reply == nil }
        if !replyNeeded {
            owner.written.withLock { $0.append(bytes) }
            return
        }
        let request: RecordedRequest? = state.withLock { s in
            s.buffer += bytes
            guard let end = Self.find(s.buffer) else { return nil }
            let head = String(decoding: s.buffer[..<end], as: UTF8.self)
            let first = head.components(separatedBy: "\r\n")[0].split(separator: " ")
            let length = head.components(separatedBy: "\r\n").compactMap { line -> Int? in
                line.lowercased().hasPrefix("content-length:") ? Int(line.dropFirst(15).trimmingCharacters(in: .whitespaces)) : nil
            }.first ?? 0
            let body = Array(s.buffer[(end + 4)...])
            guard body.count >= length else { return nil }
            return RecordedRequest(method: String(first[0]), target: String(first[1]), body: Array(body.prefix(length)))
        }
        if let request { let reply = owner.answer(request); state.withLock { $0.reply = reply } }
    }

    private static func find(_ b: [UInt8]) -> Int? {
        guard b.count >= 4 else { return nil }
        for i in 0...(b.count - 4) where b[i] == 13 && b[i + 1] == 10 && b[i + 2] == 13 && b[i + 3] == 10 { return i }
        return nil
    }

    func receive() async throws -> [UInt8]? {
        while true {
            enum Step { case chunk([UInt8]), end, wait }
            let step: Step = state.withLock { s in
                if s.isClosed { return .end }
                guard let reply = s.reply else { return .wait }
                if s.index < reply.chunks.count { defer { s.index += 1 }; return .chunk(reply.chunks[s.index]) }
                return reply.hold ? .wait : .end
            }
            switch step {
            case .chunk(let bytes): return bytes
            case .end: return nil
            case .wait:
                try Task.checkCancellation()
                try await Task.sleep(for: .milliseconds(5))
            }
        }
    }

    func close() {
        let first = state.withLock { s -> Bool in defer { s.isClosed = true }; return !s.isClosed }
        if first { owner.closed.withLock { $0 += 1 } }
    }
}

// MARK: Wire helpers

enum Wire {
    static func response(_ status: Int = 200, headers: [String: String] = [:], body: [UInt8] = []) -> [UInt8] {
        var text = "HTTP/1.1 \(status) X\r\n"
        for (k, v) in headers { text += "\(k): \(v)\r\n" }
        if headers["Transfer-Encoding"] == nil { text += "Content-Length: \(body.count)\r\n" }
        return Array((text + "\r\n").utf8) + body
    }

    static func json(_ text: String, status: Int = 200) -> [UInt8] {
        response(status, headers: ["Content-Type": "application/json"], body: Array(text.utf8))
    }

    static func chunked(_ pieces: [[UInt8]], headers: [String: String] = [:]) -> [UInt8] {
        var h = headers
        h["Transfer-Encoding"] = "chunked"
        var out = response(200, headers: h)
        for piece in pieces { out += Array(String(piece.count, radix: 16).utf8) + [13, 10] + piece + [13, 10] }
        return out + Array("0\r\n\r\n".utf8)
    }

    /// One frame of Docker's multiplexed stream.
    static func frame(_ stream: UInt8, _ text: String) -> [UInt8] {
        let payload = Array(text.utf8)
        let n = payload.count
        return [stream, 0, 0, 0, UInt8(n >> 24 & 255), UInt8(n >> 16 & 255), UInt8(n >> 8 & 255), UInt8(n & 255)] + payload
    }
}

enum Golden {
    static func data(_ name: String) -> [UInt8] {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("DockerGolden/\(name)")
        return Array((try? Data(contentsOf: url)) ?? Data())
    }

    static func text(_ name: String) -> String { String(decoding: data(name), as: UTF8.self) }
}
