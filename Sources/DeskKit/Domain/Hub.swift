import Foundation

/// A Docker Hub repository found by a search.
public struct HubImage: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var name: String
    public var description: String
    public var stars: Int
    public var official: Bool
    public var id: String { name }

    public init(name: String, description: String = "", stars: Int = 0, official: Bool = false) {
        self.name = name
        self.description = description
        self.stars = stars
        self.official = official
    }
}

/// A tag of a Docker Hub repository with the platforms it runs on (`linux/arm64`, `linux/amd64/v2`, …).
public struct HubTag: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var name: String
    public var lastUpdated: Date?
    public var platforms: [String]
    public var id: String { name }

    public init(name: String, lastUpdated: Date? = nil, platforms: [String] = []) {
        self.name = name
        self.lastUpdated = lastUpdated
        self.platforms = platforms
    }
}
