// Copyright (c) 2026 Miro Hudak (MIT), adapted from colima-desktop. See THIRD-PARTY-NOTICES.md.
import Foundation

/// A repository found by a search.
public struct ImageSearchResult: Hashable, Sendable, Identifiable, Codable {
    public var name: String
    public var description: String
    public var starCount: Int
    public var isOfficial: Bool
    public var id: String { name }

    public init(name: String, description: String, starCount: Int, isOfficial: Bool) {
        self.name = name
        self.description = description
        self.starCount = starCount
        self.isOfficial = isOfficial
    }

    /// Exact name match first, then official images, then by stars.
    public static func ranked(_ results: [ImageSearchResult], for term: String) -> [ImageSearchResult] {
        let wanted = term.trimmingCharacters(in: .whitespaces).lowercased()
        func isExact(_ result: ImageSearchResult) -> Bool { result.name == wanted || result.name == "library/\(wanted)" }
        return results.sorted { lhs, rhs in
            if isExact(lhs) != isExact(rhs) { return isExact(lhs) }
            if lhs.isOfficial != rhs.isOfficial { return lhs.isOfficial }
            if lhs.starCount != rhs.starCount { return lhs.starCount > rhs.starCount }
            return lhs.name < rhs.name
        }
    }
}

/// Operating system and CPU an image runs on.
public struct ImagePlatform: Hashable, Sendable, Codable {
    public var os: String
    public var architecture: String
    public var variant: String?

    public init(os: String, architecture: String, variant: String?) {
        self.os = os
        self.architecture = architecture
        self.variant = variant
    }
}

/// A tag of a repository.
public struct ImageTag: Hashable, Sendable, Identifiable, Codable {
    public var name: String
    public var lastUpdated: Date?
    public var platforms: [ImagePlatform]
    public var id: String { name }

    public init(name: String, lastUpdated: Date?, platforms: [ImagePlatform]) {
        self.name = name
        self.lastUpdated = lastUpdated
        self.platforms = platforms
    }
}

/// Why a catalog could not answer. `DockerImages`/the catalog turn these into DeskErrors.
public enum ImageCatalogError: Error, Equatable, Sendable {
    case rateLimited
    case unavailable(String)
}
