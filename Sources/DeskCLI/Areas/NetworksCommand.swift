import ArgumentParser
import DeskKit
import Foundation

/// `cdesk networks`: Networks of a machine: list, inspect, create, remove.
@available(macOS 26, *)
public struct NetworksCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "networks",
        abstract: "Networks of a machine: list, inspect, create, remove.",
        subcommands: [List.self, Inspect.self, Create.self, Remove.self]
    )

    public init() {}

    /// The machine every networks command works on.
    public struct MachineOption: ParsableArguments {
        @Option(name: [.short, .customLong("machine")], help: "Machine name.")
        public var machine = "default"
        public init() {}
    }

    static func client() -> NetworksClient { CLIRuntime.make().networks }

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List networks with their subnet and the containers attached.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let networks = try await NetworksCommand.client().list(target.machine)
                Output.print(networks, global) {
                    Output.table(["ID", "NAME", "DRIVER", "SCOPE", "SUBNET", "CONTAINERS"], networks.map {
                        [String($0.id.prefix(12)), $0.name, $0.driver, $0.scope, $0.subnet ?? "-", String($0.containers.count)]
                    })
                }
            }
        }
    }

    public struct Inspect: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "inspect", abstract: "Show every detail of one network.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Argument(help: "Network name or id (a prefix of the id is enough).") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let networks = try await NetworksCommand.client().list(target.machine)
                guard let network = networks.first(where: { $0.name == name })
                    ?? networks.first(where: { $0.id == name || $0.id.hasPrefix(name) }) else {
                    throw DeskError(.networkNotFound, "No network named \(name)", recovery: "Run cdesk networks ls to see the networks")
                }
                Output.print(network, global) {
                    [
                        "Name:       \(network.name)", "Id:         \(network.id)", "Driver:     \(network.driver)", "Scope:      \(network.scope)",
                        "Subnet:     \(network.subnet ?? "-")", "Gateway:    \(network.gateway ?? "-")", "Internal:   \(network.internal ? "yes" : "no")",
                        "Created:    \(network.created.formatted(.iso8601))",
                        "Containers: \(network.containers.isEmpty ? "-" : network.containers.joined(separator: ", "))",
                    ].joined(separator: "\n")
                }
            }
        }
    }

    public struct Create: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "create", abstract: "Create a network.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Option(help: "Network driver.") var driver = "bridge"
        @Argument(help: "Network name.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let network = try await NetworksCommand.client().create(target.machine, name, driver)
                Output.print(network, global) { "Created network \(network.name) (\(String(network.id.prefix(12))))" }
            }
        }
    }

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Remove a network.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: MachineOption
        @Argument(help: "Network name or id.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                try await NetworksCommand.client().remove(target.machine, name)
                Output.print(Removed(name: name), global) { "Removed network \(name)" }
            }
        }
        struct Removed: Encodable { var name: String }
    }
}
