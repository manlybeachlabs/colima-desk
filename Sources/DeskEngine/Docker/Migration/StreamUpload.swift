import DeskKit
import Foundation

extension UnixHTTPClient {
    /// Sends a request whose body arrives as a stream of pieces (another engine's answer, piped as it comes), in HTTP/1.1 chunked transfer
    /// encoding, so nothing is held whole in memory or written to a temporary file. `progress` gets the bytes sent so far.
    public func uploadStream(_ request: HTTPRequest, body: AsyncThrowingStream<[UInt8], any Error>, timeout: Duration = .seconds(600),
                             maxBodyBytes: Int = 32 * 1024 * 1024, progress: @escaping @Sendable (_ sent: Int64) -> Void) async throws -> HTTPResponse {
        var head = request
        head.body = nil
        head.headers.add("Transfer-Encoding", "chunked")
        let connection = try await transport.connect()
        defer { connection.close() }
        try await connection.send(head.encoded())
        var sent: Int64 = 0
        progress(0)
        for try await piece in body where !piece.isEmpty {
            try Task.checkCancellation()
            try await connection.send(Array(String(piece.count, radix: 16).utf8) + [13, 10] + piece + [13, 10])
            sent += Int64(piece.count)
            progress(sent)
        }
        try await connection.send(Array("0\r\n\r\n".utf8))
        let answer = HTTPRequest(method: request.method, target: request.target)
        return try await Self.withDeadline(timeout, connection: connection) {
            try await Self.receive(answer, on: connection, maxBodyBytes: maxBodyBytes)
        }
    }
}

extension DockerEngine {
    /// A streamed request body (`uploadStream`) on a versioned path; the answer's status is checked.
    public func uploadStream(_ method: String, _ suffix: String, contentType: String, body: AsyncThrowingStream<[UInt8], any Error>,
                             allowed: Set<Int> = [200, 201, 204], progress: @escaping @Sendable (_ sent: Int64) -> Void) async throws -> HTTPResponse {
        let request = HTTPRequest(method: method, target: try await path(suffix), headers: ["Content-Type": contentType])
        let response = try await http.uploadStream(request, body: body, progress: progress)
        try check(response, allowed: allowed)
        return response
    }
}
