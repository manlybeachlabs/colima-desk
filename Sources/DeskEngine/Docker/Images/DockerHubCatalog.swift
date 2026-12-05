// Copyright (c) 2026 Miro Hudak (MIT), adapted from colima-desktop. See THIRD-PARTY-NOTICES.md.
import DeskKit
import Foundation

/// Fetches an HTTPS resource. Production uses `URLSessionFetcher`; tests script the answers.
public protocol HTTPSFetching: Sendable {
    func data(from url: URL) async throws -> (Data, HTTPURLResponse)
}

public struct URLSessionFetcher: HTTPSFetching {
    public init() {}

    public func data(from url: URL) async throws -> (Data, HTTPURLResponse) {
        var request = URLRequest(url: url, timeoutInterval: 15)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw ImageCatalogError.unavailable("Unexpected response from \(url.host() ?? "the server")")
        }
        return (data, http)
    }
}

/// Docker Hub: search and tags, both from Docker Hub's web API (so they work with a stopped machine too).
public struct DockerHubCatalog: Sendable {
    public static let pageSize = 50
    private let fetcher: any HTTPSFetching

    public init(fetcher: any HTTPSFetching = URLSessionFetcher()) { self.fetcher = fetcher }

    /// Repositories matching a term, best first.
    public func search(_ term: String, limit: Int = 25) async throws -> [ImageSearchResult] {
        var components = URLComponents(string: "https://hub.docker.com/v2/search/repositories/")!
        components.queryItems = [URLQueryItem(name: "query", value: term), URLQueryItem(name: "page_size", value: String(limit))]
        let page = try await get(components.url!, HubSearchPage.self)
        return ImageSearchResult.ranked(page.results.compactMap(\.domain), for: term)
    }

    /// Recent tags, newest first; nil when the reference belongs to another registry.
    public func tags(of reference: ImageReference) async throws -> [ImageTag]? {
        guard let repository = reference.dockerHubRepository else { return nil }
        var components = URLComponents()
        components.scheme = "https"
        components.host = "hub.docker.com"
        components.path = "/v2/namespaces/\(repository.namespace)/repositories/\(repository.name)/tags"
        components.queryItems = [URLQueryItem(name: "page_size", value: String(Self.pageSize)), URLQueryItem(name: "ordering", value: "last_updated")]
        return try await get(components.url!, HubTagPage.self, notFound: HubTagPage(results: [])).results.map(\.domain)
    }

    private func get<T: Decodable>(_ url: URL, _ type: T.Type, notFound: T? = nil) async throws -> T {
        let data: Data, response: HTTPURLResponse
        do {
            (data, response) = try await fetcher.data(from: url)
        } catch let error as ImageCatalogError {
            throw Self.deskError(error)
        } catch {
            throw Self.deskError(.unavailable("Docker Hub is not reachable"))
        }
        switch response.statusCode {
        case 200:
            do { return try JSONDecoder().decode(T.self, from: data) } catch {
                throw Self.deskError(.unavailable("Docker Hub sent an answer this app cannot read"))
            }
        case 404:
            if let notFound { return notFound }
            throw Self.deskError(.unavailable("Docker Hub answered with HTTP 404"))
        case 429:
            throw Self.deskError(.rateLimited)
        default:
            throw Self.deskError(.unavailable("Docker Hub answered with HTTP \(response.statusCode)"))
        }
    }

    static func deskError(_ error: ImageCatalogError) -> DeskError {
        switch error {
        case .rateLimited:
            DeskError(.commandFailed, "Docker Hub is limiting requests", recovery: "Wait a minute and try again")
        case .unavailable(let message):
            DeskError(.commandFailed, message, recovery: "Check the internet connection; the images on the machine still work")
        }
    }
}

struct HubSearchPage: Decodable {
    struct Result: Decodable {
        let repoName: String?
        let shortDescription: String?
        let starCount: Int?
        let isOfficial: Bool?
        enum CodingKeys: String, CodingKey {
            case repoName = "repo_name", shortDescription = "short_description", starCount = "star_count", isOfficial = "is_official"
        }
        var domain: ImageSearchResult? {
            guard let repoName, !repoName.isEmpty else { return nil }
            return ImageSearchResult(name: repoName, description: shortDescription ?? "", starCount: starCount ?? 0, isOfficial: isOfficial ?? false)
        }
    }
    let results: [Result]
}

/// A page of `GET /v2/namespaces/{namespace}/repositories/{repository}/tags`.
struct HubTagPage: Decodable {
    struct Tag: Decodable {
        struct Image: Decodable {
            let os: String?
            let architecture: String?
            let variant: String?
        }

        let name: String
        let lastUpdated: String?
        let images: [Image]?

        enum CodingKeys: String, CodingKey {
            case name, images
            case lastUpdated = "last_updated"
        }

        var domain: ImageTag {
            // Only linux platforms: "unknown" entries are build attestations, other systems cannot run in the machine.
            var platforms: [ImagePlatform] = []
            for image in images ?? [] {
                guard let os = image.os, let architecture = image.architecture, os == "linux" else { continue }
                let platform = ImagePlatform(os: os, architecture: architecture, variant: image.variant)
                if !platforms.contains(platform) { platforms.append(platform) }
            }
            return ImageTag(name: name, lastUpdated: lastUpdated.flatMap(Self.date), platforms: platforms)
        }

        private static func date(_ text: String) -> Date? {
            (try? Date.ISO8601FormatStyle(includingFractionalSeconds: true).parse(text))
                ?? (try? Date.ISO8601FormatStyle().parse(text))
        }
    }

    let results: [Tag]
}
