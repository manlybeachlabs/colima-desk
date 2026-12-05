import Darwin
import DeskKit
import Foundation

// TEMPORARY (ENG-T4a): a minimal HTTP/1.1 client over a unix socket, until b-docker's transport lands. Delete this file then and
// make `DockerRequesting` a thin wrapper over the transport.

/// A response whose body arrives as a stream (chunked bodies are decoded).
public struct DockerHTTPResponse: Sendable {
    public var status: Int
    public var headers: [String: String]
    public var body: AsyncThrowingStream<Data, any Error>

    public init(status: Int, headers: [String: String] = [:], body: AsyncThrowingStream<Data, any Error>) {
        self.status = status
        self.headers = headers
        self.body = body
    }
}

/// What the stats and archive adapters need from a transport: one request, a streamed body. Cancelling the body stream closes the connection.
public protocol DockerRequesting: Sendable {
    func request(method: String, path: String, query: [String: String]) async throws -> DockerHTTPResponse
}

/// Decodes `Transfer-Encoding: chunked` incrementally.
struct ChunkedDecoder {
    private var buffer = Data()
    private var remaining = 0
    private var needsCRLF = false
    private(set) var finished = false

    mutating func feed(_ data: Data) -> [Data] {
        buffer.append(data)
        var out: [Data] = []
        while !finished {
            if needsCRLF {
                guard buffer.count >= 2 else { break }
                buffer.removeFirst(2)
                needsCRLF = false
            }
            if remaining == 0 {
                guard let end = buffer.firstRange(of: Data("\r\n".utf8)) else { break }
                let line = String(decoding: buffer[buffer.startIndex..<end.lowerBound], as: UTF8.self)
                buffer.removeSubrange(buffer.startIndex..<end.upperBound)
                let size = Int(line.split(separator: ";").first.map { $0.trimmingCharacters(in: .whitespaces) } ?? "", radix: 16) ?? 0
                if size == 0 { finished = true; break }
                remaining = size
            }
            guard !buffer.isEmpty else { break }
            let take = min(remaining, buffer.count)
            out.append(Data(buffer.prefix(take)))
            buffer.removeFirst(take)
            remaining -= take
            if remaining == 0 { needsCRLF = true }
        }
        return out
    }
}

/// Unix-socket HTTP client: one connection per request, `Connection: close`.
public struct LocalDockerHTTP: DockerRequesting {
    public let socketPath: String

    public init(socketPath: String) { self.socketPath = socketPath }

    public func request(method: String, path: String, query: [String: String] = [:]) async throws -> DockerHTTPResponse {
        var target = path
        if !query.isEmpty {
            var allowed = CharacterSet.urlQueryAllowed
            allowed.remove(charactersIn: "&+=#?")
            target += "?" + query.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value.addingPercentEncoding(withAllowedCharacters: allowed) ?? $0.value)" }.joined(separator: "&")
        }
        let socketPath = self.socketPath
        let connection = try UnixConnection(path: socketPath)
        let head = Data("\(method) \(target) HTTP/1.1\r\nHost: docker\r\nUser-Agent: cdesk\r\nConnection: close\r\n\r\n".utf8)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<DockerHTTPResponse, any Error>) in
                connection.start(request: head, onHead: { continuation.resume(returning: $0) }, onFailure: { continuation.resume(throwing: $0) })
            }
        } onCancel: {
            connection.cancel()
        }
    }
}

/// One blocking socket read loop on its own queue.
final class UnixConnection: @unchecked Sendable {
    private let fd: Int32
    private let lock = NSLock()
    private var closed = false

    init(path: String) throws {
        let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
        guard descriptor >= 0 else { throw DeskError(.dockerUnreachable, "Cannot open a socket") }
        var noSigPipe: Int32 = 1
        setsockopt(descriptor, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: address.sun_path) else {
            Darwin.close(descriptor)
            throw DeskError(.dockerUnreachable, "The Docker socket path is too long", recovery: path)
        }
        withUnsafeMutableBytes(of: &address.sun_path) { raw in
            for (index, byte) in bytes.enumerated() { raw[index] = byte }
        }
        let result = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(descriptor, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard result == 0 else {
            Darwin.close(descriptor)
            throw DeskError(.dockerUnreachable, "Cannot reach the Docker Engine of the machine", recovery: "Start the machine first")
        }
        fd = descriptor
    }

    func cancel() {
        lock.lock(); defer { lock.unlock() }
        guard !closed else { return }
        closed = true
        shutdown(fd, SHUT_RDWR)
    }

    private func closeFinally() {
        lock.lock()
        let wasClosed = closed
        closed = true
        lock.unlock()
        _ = wasClosed
        Darwin.close(fd)
    }

    func start(request: Data, onHead: @escaping @Sendable (DockerHTTPResponse) -> Void, onFailure: @escaping @Sendable (any Error) -> Void) {
        DispatchQueue.global(qos: .userInitiated).async { [self] in
            let writeOK = request.withUnsafeBytes { raw -> Bool in
                var sent = 0
                while sent < raw.count {
                    let n = Darwin.write(fd, raw.baseAddress! + sent, raw.count - sent)
                    if n <= 0 { return false }
                    sent += n
                }
                return true
            }
            guard writeOK else {
                closeFinally()
                onFailure(DeskError(.dockerUnreachable, "The Docker Engine closed the connection"))
                return
            }
            var buffer = Data()
            var scratch = [UInt8](repeating: 0, count: 64 * 1024)
            func readMore() -> Int { Darwin.read(fd, &scratch, scratch.count) }
            let separator = Data("\r\n\r\n".utf8)
            var headRange: Range<Data.Index>?
            while headRange == nil {
                let n = readMore()
                if n <= 0 {
                    closeFinally()
                    onFailure(DeskError(.dockerUnreachable, "The Docker Engine closed the connection"))
                    return
                }
                buffer.append(contentsOf: scratch[0..<n])
                headRange = buffer.firstRange(of: separator)
            }
            let headText = String(decoding: buffer[buffer.startIndex..<headRange!.lowerBound], as: UTF8.self)
            var rest = Data(buffer[headRange!.upperBound...])
            var lines = headText.components(separatedBy: "\r\n")
            let statusLine = lines.removeFirst().split(separator: " ")
            let status = statusLine.count > 1 ? Int(statusLine[1]) ?? 0 : 0
            var headers: [String: String] = [:]
            for line in lines {
                guard let colon = line.firstIndex(of: ":") else { continue }
                headers[line[..<colon].lowercased()] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
            }
            let chunked = headers["transfer-encoding"]?.lowercased().contains("chunked") == true
            var contentLength = headers["content-length"].flatMap { Int($0) }
            if method(of: request) == "HEAD" { contentLength = 0 }
            let (stream, continuation) = AsyncThrowingStream<Data, any Error>.makeStream(bufferingPolicy: .unbounded)
            continuation.onTermination = { [self] _ in cancel() }
            onHead(DockerHTTPResponse(status: status, headers: headers, body: stream))

            var decoder = ChunkedDecoder()
            var delivered = 0
            func deliver(_ data: Data) -> Bool {
                guard !data.isEmpty else { return true }
                if case .terminated = continuation.yield(data) { return false }
                return true
            }
            func handle(_ data: Data) -> Bool {
                if chunked {
                    let pieces = decoder.feed(data)
                    for piece in pieces where !deliver(piece) { return false }
                    return !decoder.finished
                }
                if let contentLength {
                    let take = min(contentLength - delivered, data.count)
                    delivered += take
                    if take > 0, !deliver(Data(data.prefix(take))) { return false }
                    return delivered < contentLength
                }
                return deliver(data)
            }
            var keepGoing = handle(rest)
            if contentLength == 0 { keepGoing = false }
            rest = Data()
            while keepGoing {
                let n = readMore()
                if n < 0 { continuation.finish(throwing: DeskError(.dockerUnreachable, "The Docker Engine closed the connection")); closeFinally(); return }
                if n == 0 { break }
                keepGoing = handle(Data(scratch[0..<n]))
            }
            continuation.finish()
            closeFinally()
        }
    }

    private func method(of request: Data) -> String {
        String(decoding: request.prefix(while: { $0 != 0x20 }), as: UTF8.self)
    }
}
