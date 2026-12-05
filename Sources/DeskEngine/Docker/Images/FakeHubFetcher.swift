import DeskKit
import Foundation

/// The Docker Hub seam of development and the live smoke (D-029: fakes first, never the real Docker Hub from a test or a smoke run).
/// `DESK_FAKE_HUB=canned` serves a small catalogue in Docker Hub's web API shape; `DESK_FAKE_HUB=offline` fails like a Mac with no network.
/// Anything else (or no variable) is the real Docker Hub.
public struct FakeHubFetcher: HTTPSFetching {
    public enum Mode: String, Sendable { case canned, offline }

    public let mode: Mode

    public init(mode: Mode) { self.mode = mode }

    /// The catalogue to use: the fake one when `DESK_FAKE_HUB` names a mode, else Docker Hub itself.
    public static func catalog(environment: [String: String] = ProcessInfo.processInfo.environment) -> DockerHubCatalog {
        guard let mode = environment["DESK_FAKE_HUB"].flatMap({ Mode(rawValue: $0.lowercased()) }) else { return DockerHubCatalog() }
        return DockerHubCatalog(fetcher: FakeHubFetcher(mode: mode))
    }

    struct Entry: Sendable {
        let name: String
        let description: String
        let stars: Int
        let official: Bool
    }

    static let entries: [Entry] = [
        Entry(name: "postgres", description: "The PostgreSQL object-relational database system", stars: 15_000, official: true),
        Entry(name: "bitnami/postgresql", description: "Bitnami container image for PostgreSQL", stars: 700, official: false),
        Entry(name: "redis", description: "Redis is the world's fastest data platform", stars: 13_000, official: true),
        Entry(name: "nginx", description: "Official build of Nginx", stars: 21_000, official: true),
        Entry(name: "alpine", description: "A minimal Docker image based on Alpine Linux", stars: 11_000, official: true),
        Entry(name: "mysql", description: "MySQL is a widely used, open-source relational database", stars: 15_000, official: true),
        Entry(name: "node", description: "Node.js is a JavaScript-based platform", stars: 13_000, official: true)
    ]

    public func data(from url: URL) async throws -> (Data, HTTPURLResponse) {
        if mode == .offline { throw URLError(.notConnectedToInternet) }
        let path = url.path
        if path.hasPrefix("/v2/search/repositories") {
            let query = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first { $0.name == "query" }?.value?.lowercased() ?? ""
            let results = Self.entries.filter { $0.name.lowercased().contains(query) }.map {
                ["repo_name": $0.name, "short_description": $0.description, "star_count": $0.stars, "is_official": $0.official] as [String: Any]
            }
            return (try Self.json(["results": results]), Self.response(url, 200))
        }
        if path.hasSuffix("/tags") {
            // /v2/namespaces/<namespace>/repositories/<name>/tags
            let parts = path.split(separator: "/").map(String.init)
            guard parts.count == 6, parts[1] == "namespaces" else { return (Data(), Self.response(url, 404)) }
            let full = parts[2] == "library" ? parts[4] : "\(parts[2])/\(parts[4])"
            guard Self.entries.contains(where: { $0.name == full }) else { return (Data(), Self.response(url, 404)) }
            let platforms: [[String: Any]] = [["os": "linux", "architecture": "arm64", "variant": "v8"], ["os": "linux", "architecture": "amd64"]]
            let tags = [("latest", "2026-11-20T10:00:00Z"), ("17", "2026-11-18T10:00:00Z"), ("16", "2026-10-02T10:00:00Z")].map {
                ["name": $0.0, "last_updated": $0.1, "images": platforms] as [String: Any]
            }
            return (try Self.json(["results": tags]), Self.response(url, 200))
        }
        return (Data(), Self.response(url, 404))
    }

    private static func json(_ object: [String: Any]) throws -> Data { try JSONSerialization.data(withJSONObject: object) }

    private static func response(_ url: URL, _ status: Int) -> HTTPURLResponse {
        HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: nil)!
    }
}
