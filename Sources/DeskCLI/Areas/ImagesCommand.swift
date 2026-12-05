import ArgumentParser
import DeskKit
import Foundation

/// `cdesk images`: Images of a machine: list, pull, remove, prune, search Docker Hub.
@available(macOS 26, *)
public struct ImagesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "images",
        abstract: "Images of a machine: list, pull, remove, prune; Docker Hub search and tags.",
        subcommands: [List.self, Pull.self, Remove.self, Prune.self, Search.self, Tags.self]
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
                let results = try await ImagesCommand.client().search(term, limit)
                Output.print(results, global) {
                    Output.table(["NAME", "STARS", "OFFICIAL", "DESCRIPTION"], results.map { [$0.name, String($0.stars), $0.official ? "yes" : "", $0.description] })
                }
            }
        }
    }

    public struct Tags: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "tags", abstract: "Recent tags of a Docker Hub repository.")
        @OptionGroup var global: GlobalOptions
        @Argument(help: "Repository, e.g. nginx or grafana/grafana.") var repository: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let tags = try await ImagesCommand.client().tags(repository)
                Output.print(tags, global) {
                    Output.table(["TAG", "UPDATED", "PLATFORMS"], tags.map { [$0.name, $0.lastUpdated.map(Format.date) ?? "", $0.platforms.joined(separator: ", ")] })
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
