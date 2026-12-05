import ArgumentParser
import DeskKit
import Foundation

/// `cdesk volumes`: Volumes of a machine: list, create, remove, prune.
@available(macOS 26, *)
public struct VolumesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "volumes",
        abstract: "Volumes of a machine: list, create, remove, prune.",
        subcommands: [List.self, Create.self, Remove.self, Prune.self]
    )

    public init() {}

    /// The machine every volumes command works on.
    public struct MachineOption: ParsableArguments {
        @Option(name: [.short, .customLong("machine")], help: "Machine name.")
        public var machine = "default"
        public init() {}
    }

    static func client() -> VolumesClient { CLIRuntime.make().volumes }

    static func size(_ volume: Volume) -> String {
        volume.sizeBytes.map { ByteCountFormatter.string(fromByteCount: $0, countStyle: .file) } ?? "-"
    }

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List volumes with their size and the containers that use them.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let volumes = try await VolumesCommand.client().list(target.machine)
                Output.print(volumes, global) {
                    Output.table(["NAME", "DRIVER", "SIZE", "USED BY"], volumes.map {
                        [$0.name, $0.driver, VolumesCommand.size($0), $0.usedBy.isEmpty ? "-" : $0.usedBy.joined(separator: ",")]
                    })
                }
            }
        }
    }

    public struct Create: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "create", abstract: "Create a volume.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Argument(help: "Volume name.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let volume = try await VolumesCommand.client().create(target.machine, name)
                Output.print(volume, global) { "Created volume \(volume.name)" }
            }
        }
    }

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Remove a volume.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Flag(name: .shortAndLong, help: "Remove even when a container uses the volume.") var force = false
        @Argument(help: "Volume name.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                try await VolumesCommand.client().remove(target.machine, name, force)
                Output.print(Removed(name: name, force: force), global) { "Removed volume \(name)" }
            }
        }
        struct Removed: Encodable { var name: String; var force: Bool }
    }

    public struct Prune: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "prune", abstract: "Remove volumes no container uses.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let result = try await VolumesCommand.client().prune(target.machine)
                Output.print(result, global) {
                    "Removed \(result.deleted.count) volume(s), \(ByteCountFormatter.string(fromByteCount: result.reclaimedBytes, countStyle: .file)) given back"
                        + result.deleted.map { "\n  \($0)" }.joined()
                }
            }
        }
    }
}
