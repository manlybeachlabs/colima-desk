// Copyright (c) 2026 Miro Hudak. MIT License. From colima-desktop (github.com/mx0r/colima-desktop), adapted for Colima Desk.
import DeskKit
import Foundation
import Synchronization

/// A streaming response: the head plus the decoded body as it arrives.
public struct HTTPStreamingResponse: Sendable {
    /// Status line and headers.
    public var head: HTTPResponseHead
    /// Body bytes after transfer decoding. Finishes at the end of the response.
    public var body: AsyncThrowingStream<[UInt8], Error>
}

/// A connection taken over after `101 Switching Protocols`.
public struct HijackedConnection: Sendable {
    /// Status line and headers of the upgrade response.
    public var head: HTTPResponseHead
    /// The raw connection; use it to send.
    public var connection: any ByteStreamConnection
    /// Bytes that arrived together with the response head.
    public var initialBytes: [UInt8]
}

/// Minimal HTTP/1.1 client. One connection per request, as the Docker CLI does for streams.
public struct UnixHTTPClient: Sendable {
    private let transport: any ByteStreamTransport
    /// How long the engine may take to answer a request (or, for a stream, to send the head). Past it the call fails with `.timeout`.
    public let requestTimeout: Duration

    /// Creates a client.
    public init(transport: any ByteStreamTransport, requestTimeout: Duration = .seconds(30)) {
        self.transport = transport
        self.requestTimeout = requestTimeout
    }

    /// Sends a request and buffers the whole response body. `timeout` replaces the client's limit for slow actions (stop, restart).
    public func send(_ request: HTTPRequest, maxBodyBytes: Int = 32 * 1024 * 1024, timeout: Duration? = nil) async throws -> HTTPResponse {
        let connection = try await transport.connect()
        defer { connection.close() }
        return try await Self.withDeadline(timeout ?? requestTimeout, connection: connection) {
            try await Self.exchange(request, on: connection, maxBodyBytes: maxBodyBytes)
        }
    }

    /// Sends a request whose body is a file, read and sent in pieces of 1 MB (an image or an archive can be gigabytes), calling `progress`
    /// with the bytes sent so far; then buffers the answer, which may take `timeout` (Docker unpacks the file before it answers).
    public func upload(_ request: HTTPRequest, file: URL, timeout: Duration = .seconds(600), maxBodyBytes: Int = 32 * 1024 * 1024,
                       progress: @escaping @Sendable (_ sent: Int64, _ total: Int64) -> Void) async throws -> HTTPResponse {
        let total = Int64((try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value ?? 0)
        guard let handle = FileHandle(forReadingAtPath: file.path) else {
            throw DeskError(.invalidInput, "Cannot read \(file.lastPathComponent)", recovery: "Choose another file")
        }
        defer { try? handle.close() }
        var head = request
        head.body = nil
        head.headers.add("Content-Length", String(total))
        let connection = try await transport.connect()
        defer { connection.close() }
        try await connection.send(head.encoded())
        var sent: Int64 = 0
        progress(0, total)
        while sent < total {
            try Task.checkCancellation()
            guard let data = try handle.read(upToCount: 1 << 20), !data.isEmpty else { break }
            try await connection.send([UInt8](data))
            sent += Int64(data.count)
            progress(sent, total)
        }
        let answer = HTTPRequest(method: request.method, target: request.target)
        return try await Self.withDeadline(timeout, connection: connection) {
            try await Self.receive(answer, on: connection, maxBodyBytes: maxBodyBytes)
        }
    }

    /// Runs `body`; when it takes longer than `limit` the connection is closed (which ends any pending read) and `.timeout` is thrown.
    static func withDeadline<T: Sendable>(_ limit: Duration, connection: any ByteStreamConnection,
                                          _ body: @escaping @Sendable () async throws -> T) async throws -> T {
        let timedOut = Mutex(false)
        do {
            return try await withThrowingTaskGroup(of: T?.self) { group in
                group.addTask { try await body() }
                group.addTask {
                    try await Task.sleep(for: limit)
                    timedOut.withLock { $0 = true }
                    connection.close()
                    return nil
                }
                defer { group.cancelAll() }
                while let result = try await group.next() {
                    if let result { return result }
                }
                throw DeskError.engineTimeout(limit)
            }
        } catch {
            // Closing the connection makes the pending read fail; the cause is the time limit.
            if timedOut.withLock({ $0 }) { throw DeskError.engineTimeout(limit) }
            throw error
        }
    }

    private static func exchange(_ request: HTTPRequest, on connection: any ByteStreamConnection, maxBodyBytes: Int) async throws -> HTTPResponse {
        try await connection.send(request.encoded())
        return try await receive(request, on: connection, maxBodyBytes: maxBodyBytes)
    }

    /// Reads the answer to `request` (already sent) and buffers its body.
    private static func receive(_ request: HTTPRequest, on connection: any ByteStreamConnection, maxBodyBytes: Int) async throws -> HTTPResponse {
        var parser = HTTPResponseParser(requestMethod: request.method)
        var head: HTTPResponseHead?
        var body: [UInt8] = []
        while true {
            let chunk = try await connection.receive()
            let events = try chunk.map { try parser.feed($0) } ?? parser.finish()
            for event in events {
                switch event {
                case .head(let value):
                    head = value
                case .body(let bytes):
                    body.append(contentsOf: bytes)
                    if body.count > maxBodyBytes { throw DeskError.invalidResponse("response body too large") }
                case .end:
                    guard let head else { throw DeskError.invalidResponse("missing response head") }
                    return HTTPResponse(head: head, body: body)
                }
            }
            if chunk == nil { throw DeskError.connectionClosed }
        }
    }

    /// Sends a request and returns once the head arrived; the body streams afterwards.
    /// Cancelling the consumer of `body` closes the connection.
    public func stream(_ request: HTTPRequest) async throws -> HTTPStreamingResponse {
        let connection = try await transport.connect()
        do {
            struct Opened: Sendable {
                var parser: HTTPResponseParser
                var pending: [[UInt8]]
                var ended: Bool
                var head: HTTPResponseHead
            }
            let opened = try await Self.withDeadline(requestTimeout, connection: connection) { () -> Opened in
                try await connection.send(request.encoded())
                var parser = HTTPResponseParser(requestMethod: request.method)
                var pending: [[UInt8]] = []
                var ended = false
                var head: HTTPResponseHead?
                while head == nil {
                    let chunk = try await connection.receive()
                    let events = try chunk.map { try parser.feed($0) } ?? parser.finish()
                    for event in events {
                        switch event {
                        case .head(let value): head = value
                        case .body(let bytes): pending.append(bytes)
                        case .end: ended = true
                        }
                    }
                    if chunk == nil, head == nil { throw DeskError.connectionClosed }
                }
                guard let head else { throw DeskError.connectionClosed }
                return Opened(parser: parser, pending: pending, ended: ended, head: head)
            }
            let head = opened.head
            let parserState = opened.parser
            let initial = opened.pending
            let alreadyEnded = opened.ended
            let body = AsyncThrowingStream<[UInt8], Error> { continuation in
                let task = Task {
                    var parser = parserState
                    for bytes in initial { continuation.yield(bytes) }
                    if alreadyEnded {
                        continuation.finish()
                        connection.close()
                        return
                    }
                    do {
                        reading: while true {
                            let chunk = try await connection.receive()
                            let events = try chunk.map { try parser.feed($0) } ?? parser.finish()
                            for event in events {
                                switch event {
                                case .head: break
                                case .body(let bytes): continuation.yield(bytes)
                                case .end: break reading
                                }
                            }
                            if chunk == nil { break }
                        }
                        continuation.finish()
                    } catch {
                        continuation.finish(throwing: Task.isCancelled ? CancellationError() : error)
                    }
                    connection.close()
                }
                continuation.onTermination = { _ in
                    task.cancel()
                    connection.close()
                }
            }
            return HTTPStreamingResponse(head: head, body: body)
        } catch {
            connection.close()
            throw error
        }
    }

    /// Sends an upgrade request (`Connection: Upgrade`, `Upgrade: tcp`) and hands over the raw connection.
    ///
    /// Docker answers `101 UPGRADED` and then streams raw bytes in both directions.
    /// On any other status the body is read and thrown as a `DeskError`.
    public func upgrade(_ original: HTTPRequest) async throws -> HijackedConnection {
        var upgrading = original
        upgrading.headers.add("Connection", "Upgrade")
        upgrading.headers.add("Upgrade", "tcp")
        let request = upgrading
        let connection = try await transport.connect()
        do {
            struct Upgraded: Sendable {
                var head: HTTPResponseHead?
                var initial: [UInt8]
                var errorBody: [UInt8]
            }
            let upgraded = try await Self.withDeadline(requestTimeout, connection: connection) { () -> Upgraded in
                try await connection.send(request.encoded())
                var parser = HTTPResponseParser(requestMethod: request.method)
                var initial: [UInt8] = []
                var head: HTTPResponseHead?
                var errorBody: [UInt8] = []
                var ended = false
                while !ended {
                    let chunk = try await connection.receive()
                    let events = try chunk.map { try parser.feed($0) } ?? parser.finish()
                    for event in events {
                        switch event {
                        case .head(let value): head = value
                        case .body(let bytes): if head?.status == 101 { initial += bytes } else { errorBody += bytes }
                        case .end: ended = true
                        }
                    }
                    if let head, head.status == 101 || head.status == 200 { break }
                    if chunk == nil { break }
                }
                return Upgraded(head: head, initial: initial, errorBody: errorBody)
            }
            let head = upgraded.head
            var initial = upgraded.initial
            let errorBody = upgraded.errorBody
            guard let head else { throw DeskError.connectionClosed }
            guard head.status == 101 || head.status == 200 else {
                throw DeskError.dockerAPI(status: head.status, message: DockerErrorBody.message(from: errorBody))
            }
            if head.status == 200 { initial = errorBody }
            return HijackedConnection(head: head, connection: connection, initialBytes: initial)
        } catch {
            connection.close()
            throw error
        }
    }
}
