import ArgumentParser
import Dependencies
import DeskKit
import Foundation

/// `cdesk images`: Images of a machine: list, pull, remove, prune, search Docker Hub.
@available(macOS 26, *)
public struct ImagesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "images",
        abstract: "Images of a machine: list, pull, remove, prune, search.",
        subcommands: [List.self, Pull.self, Remove.self, Prune.self, Search.self]
    )

    public init() {}

    /// The machine every images command works on.
    public struct MachineOption: ParsableArguments {
        @Option(name: [.short, .customLong("machine")], help: "Machine name.")
        public var machine = "default"
        public init() {}
    }

    static func client() -> ImagesClient { CLIRuntime.make().images }

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List images with the containers that use them.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let images = try await ImagesCommand.client().list(target.machine)
                Output.print(images, global) {
                    Output.table(["ID", "TAGS", "SIZE", "USED BY", "CREATED"], images.map {
                        [$0.shortID, $0.tags.isEmpty ? "<dangling>" : $0.tags.joined(separator: ","), Format.bytes($0.sizeBytes), String($0.containers),
                         Format.date($0.created)]
                    })
                }
            }
        }
    }

    public struct Pull: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "pull", abstract: "Pull an image and show the progress per layer.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Argument(help: "Image name, e.g. nginx:latest.") var reference: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                var events: [PullProgress] = []
                for try await progress in ImagesCommand.client().pull(target.machine, reference) {
                    events.append(progress)
                    if !global.json { print(Format.pull(progress)) }
                }
                if global.json { Output.print(events, global) { "" } }
            }
        }
    }

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Delete an image.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Flag(name: .shortAndLong, help: "Delete even when a container uses the image.") var force = false
        @Argument(help: "Image id or name.") var image: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                try await ImagesCommand.client().remove(target.machine, image, force)
                Output.print(Removed(image: image, force: force), global) { "Deleted \(image)" }
            }
        }
        struct Removed: Encodable { var image: String; var force: Bool }
    }

    public struct Prune: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "prune", abstract: "Delete dangling images (--all: every unused image).")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Flag(name: .shortAndLong, help: "Every unused image, not only dangling ones.") var all = false
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let result = try await ImagesCommand.client().prune(target.machine, all)
                Output.print(result, global) { "Deleted \(result.deleted.count) items, freed \(Format.bytes(result.reclaimedBytes))" }
            }
        }
    }

    public struct Search: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "search", abstract: "Search Docker Hub.")
        @OptionGroup var global: GlobalOptions
        @Option(help: "Most results to show.") var limit = 25
        @Argument(help: "Search term.") var term: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let results = try await HubSearch.search(term, limit: limit)
                Output.print(results, global) {
                    Output.table(["NAME", "STARS", "OFFICIAL", "DESCRIPTION"], results.map { [$0.name, String($0.stars), $0.official ? "yes" : "", $0.description] })
                }
            }
        }
    }

    enum Format {
        static func bytes(_ value: Int64) -> String { ByteCountFormatter.string(fromByteCount: value, countStyle: .file) }
        static func date(_ date: Date) -> String { date.formatted(.iso8601.year().month().day()) }
        static func pull(_ p: PullProgress) -> String {
            var line = p.layer.map { "\($0): " } ?? ""
            line += p.status
            if let current = p.currentBytes, let total = p.totalBytes { line += " \(bytes(current))/\(bytes(total))" }
            return line
        }
    }
}

/// CONTRACT-REQUEST: Docker Hub search belongs in `ImagesClient` (DeskEngine has `DockerHubCatalog`); DeskCLI cannot import
/// DeskEngine, so this small stand-in asks Docker Hub itself until the contract has `search`/`tags`.
enum HubSearch {
    struct Row: Codable { var name: String; var description: String; var stars: Int; var official: Bool }
    /// Tests and flows replace this (no network in the fake flow).
    nonisolated(unsafe) static var fetch: @Sendable (URL) async throws -> (Data, Int) = { url in
        var request = URLRequest(url: url, timeoutInterval: 15)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        let (data, response) = try await URLSession.shared.data(for: request)
        return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
    }

    static func search(_ term: String, limit: Int) async throws -> [Row] {
        var components = URLComponents(string: "https://hub.docker.com/v2/search/repositories/")!
        components.queryItems = [URLQueryItem(name: "query", value: term), URLQueryItem(name: "page_size", value: String(limit))]
        let data: Data, status: Int
        do { (data, status) = try await fetch(components.url!) } catch {
            throw DeskError(.commandFailed, "Docker Hub is not reachable", recovery: "Check the internet connection")
        }
        guard status != 429 else { throw DeskError(.commandFailed, "Docker Hub is limiting requests", recovery: "Wait a minute and try again") }
        guard status == 200, let page = try? JSONDecoder().decode(Page.self, from: data) else {
            throw DeskError(.commandFailed, "Docker Hub answered with HTTP \(status)")
        }
        let wanted = term.lowercased()
        return page.results.compactMap { r -> Row? in
            r.repo_name.map { Row(name: $0, description: r.short_description ?? "", stars: r.star_count ?? 0, official: r.is_official ?? false) }
        }.sorted { a, b in
            let ea = a.name == wanted, eb = b.name == wanted
            if ea != eb { return ea }
            if a.official != b.official { return a.official }
            return a.stars != b.stars ? a.stars > b.stars : a.name < b.name
        }
    }

    struct Page: Decodable {
        struct R: Decodable { var repo_name: String?; var short_description: String?; var star_count: Int?; var is_official: Bool? }
        var results: [R]
    }
}
