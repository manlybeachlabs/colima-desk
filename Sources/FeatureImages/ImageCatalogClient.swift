import Dependencies
import DependenciesMacros
import Foundation

/// An image the registry search found.
public struct CatalogImage: Identifiable, Equatable, Hashable, Sendable {
    public var name: String
    public var summary: String
    public var stars: Int
    public var isOfficial: Bool
    public var id: String { name }

    public init(name: String, summary: String, stars: Int = 0, isOfficial: Bool = false) {
        self.name = name; self.summary = summary; self.stars = stars; self.isOfficial = isOfficial
    }
}

/// Searches Docker Hub for images and lists the tags of one.
/// CONTRACT-REQUEST: the shared DeskKit has no registry client; this one lives in FeatureImages with a fixed catalogue until the coordinator adds one
/// (`search(query)`, `tags(repository)`; live: Docker Hub's public search and tags API, as colima-desktop's NewContainer does).
@DependencyClient
public struct ImageCatalogClient: Sendable {
    public var search: @Sendable (_ query: String) async throws -> [CatalogImage]
    public var tags: @Sendable (_ repository: String) async throws -> [String]
}

extension ImageCatalogClient: DependencyKey {
    public static let liveValue = ImageCatalogClient.fixed
    public static let previewValue = ImageCatalogClient.fixed
    public static let testValue = ImageCatalogClient()

    /// A fixed catalogue: what the fake world offers to pull.
    public static let fixed = ImageCatalogClient(
        search: { query in
            let q = query.lowercased()
            guard q.count >= 2 else { return [] }
            return CatalogData.images.filter { $0.name.contains(q) || $0.summary.lowercased().contains(q) }.prefix(8).map { $0 }
        },
        tags: { repository in CatalogData.tags[repository.replacingOccurrences(of: "library/", with: "")] ?? [] }
    )
}

extension DependencyValues {
    public var imageCatalog: ImageCatalogClient {
        get { self[ImageCatalogClient.self] }
        set { self[ImageCatalogClient.self] = newValue }
    }
}

enum CatalogData {
    static let images: [CatalogImage] = [
        CatalogImage(name: "nginx", summary: "Official build of Nginx", stars: 21_000, isOfficial: true),
        CatalogImage(name: "postgres", summary: "The PostgreSQL object-relational database system", stars: 13_000, isOfficial: true),
        CatalogImage(name: "redis", summary: "Redis is the world's fastest data platform for caching, vector search and NoSQL databases", stars: 13_000, isOfficial: true),
        CatalogImage(name: "node", summary: "Node.js is a JavaScript-based platform for server-side and networking applications", stars: 13_000, isOfficial: true),
        CatalogImage(name: "python", summary: "Python is an interpreted, interactive, object-oriented, open-source programming language", stars: 9_000, isOfficial: true),
        CatalogImage(name: "mysql", summary: "MySQL is a widely used, open-source relational database management system", stars: 15_000, isOfficial: true),
        CatalogImage(name: "alpine", summary: "A minimal Docker image based on Alpine Linux with a complete package index", stars: 11_000, isOfficial: true),
        CatalogImage(name: "ubuntu", summary: "Ubuntu is a Debian-based Linux operating system based on free software", stars: 17_000, isOfficial: true),
        CatalogImage(name: "grafana/grafana", summary: "The official Grafana docker image", stars: 3_000),
        CatalogImage(name: "prom/prometheus", summary: "The Prometheus monitoring system and time series database", stars: 1_000),
        CatalogImage(name: "bitnami/postgresql", summary: "Bitnami container image for PostgreSQL", stars: 300),
    ]

    static let tags: [String: [String]] = [
        "nginx": ["latest", "1.27", "1.27-alpine", "stable", "alpine", "mainline"],
        "postgres": ["latest", "17", "16", "16-alpine", "15", "14", "13"],
        "redis": ["latest", "7", "7-alpine", "6.2", "alpine"],
        "node": ["latest", "22", "22-alpine", "20", "20-alpine", "lts"],
        "python": ["latest", "3.13", "3.12", "3.12-slim", "3.11", "slim"],
        "mysql": ["latest", "9", "8.4", "8.0", "lts"],
        "alpine": ["latest", "3.21", "3.20", "3.19", "edge"],
        "ubuntu": ["latest", "24.04", "22.04", "20.04", "rolling"],
        "grafana/grafana": ["latest", "11.3.0", "11.2.2", "10.4.12"],
        "prom/prometheus": ["latest", "v3.0.0", "v2.55.1", "v2.53.3"],
        "bitnami/postgresql": ["latest", "17", "16"],
    ]
}
