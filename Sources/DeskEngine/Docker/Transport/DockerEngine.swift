// Copyright (c) 2026 Miro Hudak. MIT License. Plumbing adapted from colima-desktop's DockerEngineClient.
import DeskKit
import Foundation
import Synchronization

/// The Docker Engine API of one machine: one unix socket, versioned paths, JSON and stream plumbing.
///
/// Every area (containers, images, volumes, networks, stats, archive) builds its calls on this type in its own folder.
/// The socket path comes from the machine (`Machine.dockerSocket`); nothing is hard-coded.
public final class DockerEngine: Sendable {
    /// The API version this app is written against. Docker 25 to 29 accept it.
    public static let pinnedVersion = DockerAPIVersion(1, 44)

    /// The oldest API the adapters are written for (Docker 20.10).
    public static let oldestVersion = DockerAPIVersion(1, 41)

    public let http: UnixHTTPClient
    /// The settled version, or the one `/version` request in flight (single-flight: callers that arrive together share it).
    private struct Negotiation {
        var version: DockerAPIVersion?
        var inFlight: Task<DockerAPIVersion, any Error>?
    }
    private let negotiation = Mutex(Negotiation())
    /// How many `/version` requests were sent (for tests).
    private let requests = Mutex(0)
    var versionRequests: Int { requests.withLock { $0 } }

    public convenience init(socketPath: String) {
        self.init(transport: NWUnixTransport(socketPath: socketPath))
    }

    /// Any transport (tests use an in-memory one).
    public init(transport: any ByteStreamTransport) {
        http = UnixHTTPClient(transport: transport)
    }

    // MARK: Version negotiation

    /// Asks `/version` once and settles on `min(pinned, server's API version)`, never below the server's minimum.
    @discardableResult
    public func negotiate() async throws -> DockerAPIVersion {
        let task: Task<DockerAPIVersion, any Error> = negotiation.withLock { state in
            if let known = state.version { return Task { known } }
            if let flying = state.inFlight { return flying }
            let created = Task { try await self.fetchVersion() }
            state.inFlight = created
            return created
        }
        do {
            let chosen = try await task.value
            negotiation.withLock { $0.version = chosen; $0.inFlight = nil }
            return chosen
        } catch {
            // A failure is not remembered: the next call asks again.
            negotiation.withLock { $0.inFlight = nil }
            throw error
        }
    }

    private func fetchVersion() async throws -> DockerAPIVersion {
        requests.withLock { $0 += 1 }
        let response = try await http.send(HTTPRequest(method: "GET", target: "/version"))
        try check(response, allowed: [200])
        let version = try DockerJSON.decode(DockerAPI.Version.self, from: response.body, endpoint: "/version")
        let maximum = version.apiVersion.flatMap(DockerAPIVersion.init) ?? Self.pinnedVersion
        let minimum = version.minAPIVersion.flatMap(DockerAPIVersion.init) ?? DockerAPIVersion(1, 24)
        guard maximum >= Self.oldestVersion else {
            throw DeskError.unsupportedEngine("API \(maximum) is older than \(Self.oldestVersion)")
        }
        // Older engine: speak its newest version. Newer engine that dropped ours: speak its minimum.
        return max(min(Self.pinnedVersion, maximum), minimum)
    }

    /// A versioned path, e.g. `/v1.44/containers/json`.
    public func path(_ suffix: String) async throws -> String {
        "/v\(try await negotiate())\(suffix)"
    }

    // MARK: Requests

    public func send(_ method: String, _ suffix: String, body: [UInt8]? = nil, allowed: Set<Int> = [200, 204],
                     timeout: Duration? = nil) async throws -> HTTPResponse {
        let headers: HTTPHeaders = body == nil ? [:] : ["Content-Type": "application/json"]
        let response = try await http.send(HTTPRequest(method: method, target: try await path(suffix), headers: headers, body: body), timeout: timeout)
        try check(response, allowed: allowed)
        return response
    }

    /// Sends a file as the request body (`Content-Type: application/x-tar`), with the bytes sent so far; the answer's status is checked.
    public func upload(_ method: String, _ suffix: String, file: URL, allowed: Set<Int> = [200, 201, 204],
                       progress: @escaping @Sendable (_ sent: Int64, _ total: Int64) -> Void) async throws -> HTTPResponse {
        let request = HTTPRequest(method: method, target: try await path(suffix), headers: ["Content-Type": "application/x-tar"])
        let response = try await http.upload(request, file: file, progress: progress)
        try check(response, allowed: allowed)
        return response
    }

    public func getJSON<T: Decodable>(_ type: T.Type, _ suffix: String) async throws -> T {
        let response = try await send("GET", suffix, allowed: [200])
        return try DockerJSON.decode(type, from: response.body, endpoint: suffix)
    }

    public func postJSON<Body: Encodable>(_ suffix: String, body: Body, allowed: Set<Int> = [200, 201, 204]) async throws -> HTTPResponse {
        try await send("POST", suffix, body: Array(try JSONEncoder().encode(body)), allowed: allowed)
    }

    /// Opens a streaming GET/POST; an error status is read and thrown.
    public func stream(_ method: String, _ suffix: String) async throws -> HTTPStreamingResponse {
        let response = try await http.stream(HTTPRequest(method: method, target: try await path(suffix)))
        guard response.head.status == 200 else {
            var body: [UInt8] = []
            for try await bytes in response.body { body += bytes }
            throw DeskError.dockerAPI(status: response.head.status, message: DockerErrorBody.message(from: body))
        }
        return response
    }

    public func check(_ response: HTTPResponse, allowed: Set<Int>) throws {
        guard allowed.contains(response.head.status) else {
            throw DeskError.dockerAPI(status: response.head.status, message: DockerErrorBody.message(from: response.body))
        }
    }

    // MARK: Encoding helpers

    /// Percent-encodes a query value; `+`, `&` and `=` must not reach the engine raw.
    public static func queryValue(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~/:@"))) ?? value
    }

    /// Percent-encodes one path component.
    public static func escape(_ component: String) -> String {
        component.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/?#"))) ?? component
    }
}

/// Decoding of Engine API payloads (PascalCase keys become camelCase; every field optional so engine drift does not break decoding).
enum DockerJSON {
    static var decoder: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .custom { keys in
            let key = keys.last!.stringValue
            return AnyKey(key.prefix(1).lowercased() + key.dropFirst())
        }
        return decoder
    }

    private struct AnyKey: CodingKey {
        var stringValue: String
        var intValue: Int? { nil }
        init(_ string: String) { stringValue = string }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    static func decode<T: Decodable>(_ type: T.Type, from bytes: [UInt8], endpoint: String) throws -> T {
        do {
            return try decoder.decode(type, from: Data(bytes))
        } catch {
            throw DeskError.invalidResponse("\(endpoint): \(error)")
        }
    }
}

/// Payloads shared by every area.
enum DockerAPI {
    struct Version: Decodable {
        let version: String?
        let apiVersion: String?
        let minAPIVersion: String?
    }
}
