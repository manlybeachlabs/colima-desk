// Copyright (c) 2026 Miro Hudak (MIT), adapted from colima-desktop. See THIRD-PARTY-NOTICES.md.
import DeskKit
import Foundation
import Synchronization

/// The little of an engine connection that images need. b-docker's `DockerTransport` provides the real one (a unix socket per
/// profile); tests script it with golden files. `target` is path and query, e.g. `/images/json`.
public protocol ImagesHTTP: Sendable {
    func send(_ method: String, _ target: String) async throws -> (status: Int, body: Data)
    /// Like `send`, with a longer deadline for a delete or a prune of many layers (the default ignores it).
    func send(_ method: String, _ target: String, timeout: Duration?) async throws -> (status: Int, body: Data)
    /// A streamed answer; cancelling the consuming task closes the connection.
    func stream(_ method: String, _ target: String) async throws -> (status: Int, body: AsyncThrowingStream<Data, any Error>)
    /// Sends a file as the body, with the bytes sent so far (Import: `POST /images/load`).
    func upload(_ method: String, _ target: String, file: URL, progress: @escaping @Sendable (Int64, Int64) -> Void) async throws -> (status: Int, body: Data)
}

extension ImagesHTTP {
    public func upload(_ method: String, _ target: String, file: URL, progress: @escaping @Sendable (Int64, Int64) -> Void) async throws -> (status: Int, body: Data) {
        let data = try Data(contentsOf: file)
        progress(Int64(data.count), Int64(data.count))
        return try await send(method, target)
    }

    public func send(_ method: String, _ target: String, timeout: Duration?) async throws -> (status: Int, body: Data) {
        try await send(method, target)
    }
}

/// Images of one Docker engine: list with in-use counts, pull with progress per layer, delete, prune.
public struct DockerImages: Sendable {
    private let http: any ImagesHTTP

    public init(http: any ImagesHTTP) { self.http = http }

    // MARK: List

    public func list() async throws -> [ContainerImage] {
        async let imageAnswer = http.send("GET", "/images/json")
        async let containerAnswer = http.send("GET", "/containers/json?all=1")
        let (images, containers) = try await (imageAnswer, containerAnswer)
        try Self.check(images.status, images.body, subject: nil)
        try Self.check(containers.status, containers.body, subject: nil)
        let decoder = JSONDecoder()
        let rows = try Self.decode([APIImage].self, images.body, decoder)
        let users = try Self.decode([APIContainerRef].self, containers.body, decoder)
        var counts: [String: Int] = [:]
        for user in users { if let id = user.imageID { counts[id, default: 0] += 1 } }
        let architectures = await architectures(of: rows.map(\.id))
        return rows
            .map { row in
                ContainerImage(
                    id: row.id,
                    tags: (row.repoTags ?? []).filter { $0 != "<none>:<none>" },
                    sizeBytes: row.size ?? 0,
                    created: Date(timeIntervalSince1970: TimeInterval(row.created ?? 0)),
                    containers: counts[row.id] ?? 0,
                    architecture: architectures[row.id] ?? "")
            }
            .sorted { $0.created > $1.created }
    }

    /// The architecture of each image (the row's badge, parity I3). `/images/json` does not carry it, so each image is inspected once:
    /// an image id names its content, so the answer is kept for good. A failed inspect leaves the architecture empty (no badge).
    func architectures(of ids: [String]) async -> [String: String] {
        var known = Self.architectureCache.withLock { cache in ids.reduce(into: [String: String]()) { if let a = cache[$1] { $0[$1] = a } } }
        let missing = ids.filter { known[$0] == nil }
        guard !missing.isEmpty else { return known }
        let http = http
        await withTaskGroup(of: (String, String?).self) { group in
            var next = missing.makeIterator()
            func add() -> Bool {
                guard let id = next.next() else { return false }
                group.addTask {
                    guard let answer = try? await http.send("GET", "/images/\(Self.path(id))/json"), (200..<300).contains(answer.status),
                          let inspect = try? JSONDecoder().decode(APIImageArch.self, from: answer.body) else { return (id, nil) }
                    return (id, inspect.architecture)
                }
                return true
            }
            for _ in 0..<8 where add() {}
            while let (id, arch) = await group.next() {
                if let arch, !arch.isEmpty { known[id] = arch }
                _ = add()
            }
        }
        Self.architectureCache.withLock { cache in for (id, arch) in known { cache[id] = arch } }
        return known
    }

    private static let architectureCache = Mutex<[String: String]>([:])

    // MARK: Load (Import)

    /// Loads the images of a `docker save` archive (`POST /images/load?quiet=1`), with the bytes sent so far; the last event names what
    /// Docker loaded ("redis:7", or the image id of an untagged one). Docker reports a bad archive inside a 200 answer: that ends the stream
    /// with its message.
    public func load(from file: URL) -> AsyncThrowingStream<UploadProgress, any Error> {
        let http = http
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let total = Mutex<Int64>(0)
                    let answer = try await http.upload("POST", "/images/load?quiet=1", file: file) { sent, all in
                        total.withLock { $0 = all }
                        continuation.yield(UploadProgress(sentBytes: sent, totalBytes: all))
                    }
                    try Self.check(answer.status, answer.body, subject: nil)
                    let made = try Self.loaded(answer.body)
                    let size = total.withLock { $0 }
                    continuation.yield(UploadProgress(sentBytes: size, totalBytes: size, made: made))
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// The references in a load answer (`{"stream":"Loaded image: redis:7\n"}` lines); an `error` line throws its message in plain words.
    static func loaded(_ body: Data) throws -> [String] {
        var made: [String] = []
        for line in body.split(separator: UInt8(ascii: "\n")) where !line.isEmpty {
            guard let message = try? JSONDecoder().decode(LoadStreamLine.self, from: Data(line)) else { continue }
            if let error = message.error ?? message.errorDetail?.message {
                throw DeskError(.invalidInput, "Docker could not load this file: \(error)", recovery: "Choose an archive made by docker save")
            }
            for text in (message.stream ?? "").split(separator: "\n") {
                for prefix in ["Loaded image: ", "Loaded image ID: "] where text.hasPrefix(prefix) {
                    made.append(String(text.dropFirst(prefix.count)).trimmingCharacters(in: .whitespaces))
                }
            }
        }
        return made
    }

    // MARK: Pull

    /// Streams the progress of a pull. An error inside the stream ends it with a DeskError.
    public func pull(_ reference: String) -> AsyncThrowingStream<PullProgress, any Error> {
        guard let parsed = ImageReference(reference) else {
            return AsyncThrowingStream { $0.finish(throwing: DeskError(.invalidInput, "“\(reference)” is not a valid image name", recovery: "Use a name like nginx:latest or ghcr.io/owner/app:1.0")) }
        }
        let parameters = parsed.pullParameters
        let target = "/images/create?fromImage=\(Self.query(parameters.fromImage))&tag=\(Self.query(parameters.tag))"
        let http = http
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let response = try await http.stream("POST", target)
                    guard response.status == 200 else {
                        var body = Data()
                        for try await chunk in response.body { body.append(chunk) }
                        throw Self.pullStatusError(response.status, body, reference: reference)
                    }
                    var decoder = PullMessageDecoder()
                    func deliver(_ messages: [PullMessage]) throws {
                        for message in messages {
                            if let error = message.error { throw Self.pullError(error, reference: reference) }
                            if let progress = message.progress { continuation.yield(progress) }
                        }
                    }
                    for try await chunk in response.body { try deliver(decoder.feed(Array(chunk))) }
                    try deliver(decoder.flush())
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: DeskError(.cancelled, "Pull of \(reference) was cancelled"))
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    // MARK: Remove, prune

    /// A delete or a prune of a big image set may take minutes; past the default 30 s the app would call it a timeout while the engine keeps deleting.
    static let longTimeout: Duration = .seconds(600)

    public func remove(_ id: String, force: Bool) async throws {
        let answer = try await http.send("DELETE", "/images/\(Self.path(id))?force=\(force ? 1 : 0)&noprune=0", timeout: Self.longTimeout)
        try Self.check(answer.status, answer.body, subject: id, forced: force)
    }

    public func prune(all: Bool) async throws -> PruneResult {
        let filters = #"{"dangling":["\#(all ? "false" : "true")"]}"#
        let answer = try await http.send("POST", "/images/prune?filters=\(Self.query(filters))", timeout: Self.longTimeout)
        try Self.check(answer.status, answer.body, subject: nil)
        let report = try Self.decode(APIPrune.self, answer.body, JSONDecoder())
        let deleted = (report.imagesDeleted ?? []).compactMap { $0.deleted ?? $0.untagged }
        return PruneResult(deleted: deleted, reclaimedBytes: report.spaceReclaimed ?? 0)
    }

    // MARK: Helpers

    static func query(_ text: String) -> String {
        text.addingPercentEncoding(withAllowedCharacters: CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")) ?? text
    }

    static func path(_ text: String) -> String {
        text.addingPercentEncoding(withAllowedCharacters: CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~:@")) ?? text
    }

    static func decode<T: Decodable>(_ type: T.Type, _ data: Data, _ decoder: JSONDecoder) throws -> T {
        do { return try decoder.decode(T.self, from: data) } catch {
            throw DeskError.invalidResponse("\(T.self)")
        }
    }

    static func check(_ status: Int, _ body: Data, subject: String?, forced: Bool = false) throws {
        guard !(200..<300).contains(status) else { return }
        throw apiError(status, body, subject: subject, forced: forced)
    }

    static func apiError(_ status: Int, _ body: Data, subject: String?, forced: Bool = false) -> DeskError {
        let message = (try? JSONDecoder().decode(APIMessage.self, from: body))?.message ?? "HTTP \(status)"
        switch status {
        case 404:
            return DeskError(.imageNotFound, "Image \(subject ?? "") not found".replacingOccurrences(of: "  ", with: " "), recovery: "List the images to see what exists")
        case 409:
            if message.contains("referenced in multiple repositories") {
                return DeskError(.inUse, "Image \(subject ?? "") has several tags: \(message)", recovery: "Delete it by tag, or delete with force")
            }
            return DeskError(.inUse, "Image \(subject ?? "") is in use by a container", recovery: forced ? "Remove the container first" : "Remove the container, or delete with force")
        default:
            return DeskError(.commandFailed, message)
        }
    }

    /// Colima Desk v0.1 does not send registry credentials (X-Registry-Auth): private images cannot be pulled from the app.
    static let pullRecovery = "Check the name and the tag. Private registries need a sign-in, which Colima Desk does not support in v0.1"

    /// A refused pull (HTTP error before the stream starts): keep the registry's text.
    static func pullStatusError(_ status: Int, _ body: Data, reference: String) -> DeskError {
        let message = (try? JSONDecoder().decode(APIMessage.self, from: body))?.message ?? "HTTP \(status)"
        if status == 404 || status == 401 || status == 403 {
            return DeskError(.imageNotFound, message, recovery: Self.pullRecovery)
        }
        return DeskError(.commandFailed, message)
    }

    static func pullError(_ message: String, reference: String) -> DeskError {
        let lower = message.lowercased()
        if lower.contains("not found") || lower.contains("does not exist") || lower.contains("access denied") || lower.contains("manifest unknown") {
            return DeskError(.imageNotFound, message, recovery: Self.pullRecovery)
        }
        return DeskError(.commandFailed, message)
    }
}

// MARK: Engine JSON

struct APIImage: Decodable {
    let id: String
    let repoTags: [String]?
    let created: Int64?
    let size: Int64?
    enum CodingKeys: String, CodingKey { case id = "Id", repoTags = "RepoTags", created = "Created", size = "Size" }
}

struct LoadStreamLine: Decodable {
    struct Detail: Decodable { let message: String? }
    let stream: String?
    let error: String?
    let errorDetail: Detail?
}

struct APIImageArch: Decodable {
    let architecture: String?
    enum CodingKeys: String, CodingKey { case architecture = "Architecture" }
}

struct APIContainerRef: Decodable {
    let imageID: String?
    enum CodingKeys: String, CodingKey { case imageID = "ImageID" }
}

struct APIMessage: Decodable { let message: String? }

struct APIPrune: Decodable {
    struct Item: Decodable {
        let untagged: String?
        let deleted: String?
        enum CodingKeys: String, CodingKey { case untagged = "Untagged", deleted = "Deleted" }
    }
    let imagesDeleted: [Item]?
    let spaceReclaimed: Int64?
    enum CodingKeys: String, CodingKey { case imagesDeleted = "ImagesDeleted", spaceReclaimed = "SpaceReclaimed" }
}

/// One line of the pull stream (Docker's JSON message format).
struct PullMessage: Equatable, Sendable {
    var id: String?
    var status: String?
    var current: Int64?
    var total: Int64?
    var error: String?

    /// The DeskKit line; nil for a message without a status.
    var progress: PullProgress? {
        guard let status else { return nil }
        // "Pulling from library/redis" carries the tag as id: that is an overall line, not a layer.
        let isLayer = id != nil && !status.hasPrefix("Pulling from")
        return PullProgress(layer: isLayer ? id : nil, status: status, currentBytes: current, totalBytes: total)
    }
}

struct PullStreamLine: Decodable {
    struct Detail: Decodable { let current: Int64?; let total: Int64? }
    let id: String?
    let status: String?
    let error: String?
    let progressDetail: Detail?

    var message: PullMessage {
        PullMessage(id: id, status: status, current: progressDetail?.current, total: (progressDetail?.total).flatMap { $0 > 0 ? $0 : nil }, error: error)
    }
}

/// Splits the pull stream into messages: one JSON object per line, lines end in CRLF, and network chunks split lines anywhere.
struct PullMessageDecoder {
    private var buffer: [UInt8] = []

    mutating func feed(_ bytes: [UInt8]) -> [PullMessage] {
        buffer += bytes
        var messages: [PullMessage] = []
        while let newline = buffer.firstIndex(of: 10) {
            let line = Array(buffer[..<newline])
            buffer.removeSubrange(...newline)
            if let message = Self.decode(line) { messages.append(message) }
        }
        return messages
    }

    mutating func flush() -> [PullMessage] {
        defer { buffer = [] }
        return Self.decode(buffer).map { [$0] } ?? []
    }

    private static func decode(_ line: [UInt8]) -> PullMessage? {
        let trimmed = line.last == 13 ? Array(line.dropLast()) : line
        guard !trimmed.isEmpty else { return nil }
        return (try? JSONDecoder().decode(PullStreamLine.self, from: Data(trimmed)))?.message
    }
}

// MARK: On the real transport

/// `ImagesHTTP` over b-docker's `DockerEngine`: versioned paths, statuses handed back to the adapter.
struct EngineImagesHTTP: ImagesHTTP {
    let engine: DockerEngine

    func send(_ method: String, _ target: String) async throws -> (status: Int, body: Data) {
        try await send(method, target, timeout: nil)
    }

    func send(_ method: String, _ target: String, timeout: Duration?) async throws -> (status: Int, body: Data) {
        let response = try await engine.http.send(HTTPRequest(method: method, target: try await engine.path(target)), timeout: timeout)
        return (response.head.status, Data(response.body))
    }

    func upload(_ method: String, _ target: String, file: URL, progress: @escaping @Sendable (Int64, Int64) -> Void) async throws -> (status: Int, body: Data) {
        let request = HTTPRequest(method: method, target: try await engine.path(target), headers: ["Content-Type": "application/x-tar"])
        let response = try await engine.http.upload(request, file: file, progress: progress)
        return (response.head.status, Data(response.body))
    }

    func stream(_ method: String, _ target: String) async throws -> (status: Int, body: AsyncThrowingStream<Data, any Error>) {
        let response = try await engine.http.stream(HTTPRequest(method: method, target: try await engine.path(target)))
        let bytes = response.body
        let body = AsyncThrowingStream<Data, any Error> { continuation in
            let task = Task {
                do {
                    for try await chunk in bytes { continuation.yield(Data(chunk)) }
                    continuation.finish()
                } catch { continuation.finish(throwing: error) }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
        return (response.head.status, body)
    }
}

extension DockerImages {
    public init(engine: DockerEngine) { self.init(http: EngineImagesHTTP(engine: engine)) }
}
