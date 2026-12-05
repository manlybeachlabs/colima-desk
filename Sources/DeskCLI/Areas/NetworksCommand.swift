import ArgumentParser
import DeskKit
import Foundation

/// `cdesk networks`: Networks of a machine: list, inspect, create, remove, prune.
@available(macOS 26, *)
public struct NetworksCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "networks",
        abstract: "Networks of a machine: list, inspect, create, remove, prune.",
        subcommands: [List.self, Inspect.self, Create.self, Remove.self, Prune.self]
    )

    public init() {}

    static func client() -> NetworksClient { CLIRuntime.make().networks }

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List networks with their subnet and the containers attached.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: ResourceMachineOption
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.resolve()
                let networks = try await NetworksCommand.client().list(machine)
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
        @OptionGroup var target: ResourceMachineOption
        @Argument(help: "Network name or id (a prefix of the id is enough).") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.resolve()
                let networks = try await NetworksCommand.client().list(machine)
                let network: Network
                if let exact = networks.first(where: { $0.name == name || $0.id == name }) {
                    network = exact
                } else {
                    let matches = networks.filter { !name.isEmpty && $0.id.hasPrefix(name) }
                    guard let first = matches.first else {
                        throw DeskError(.networkNotFound, "Network \(name) not found", recovery: "Run cdesk networks ls to see the networks")
                    }
                    guard matches.count == 1 else {
                        throw DeskError(.invalidInput, "\(name) matches \(matches.count) networks", recovery: "Use more characters of the id, or the name")
                    }
                    network = first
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
        @OptionGroup var target: ResourceMachineOption
        @Option(help: "Network driver.") var driver = "bridge"
        @Argument(help: "Network name.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.resolve()
                let network = try await NetworksCommand.client().create(machine, name, driver)
                Output.print(network, global) { "Created network \(network.name) (\(String(network.id.prefix(12))))" }
            }
        }
    }

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Remove a network.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: ResourceMachineOption
        @Argument(help: "Network name or id.") var name: String
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.resolve()
                try await NetworksCommand.client().remove(machine, name)
                Output.print(Removed(name: name), global) { "Removed network \(name)" }
            }
        }
        struct Removed: Encodable { var name: String }
    }

    public struct Prune: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "prune", abstract: "Remove networks no container uses (asks first unless --force).")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var target: ResourceMachineOption
        @OptionGroup var confirmation: ConfirmOptions
        public init() {}
        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.resolve()
                try confirmation.confirm("Remove every network no container uses?", json: global.json)
                let result = try await NetworksCommand.client().prune(machine)
                Output.print(result, global) { "Removed \(result.deleted.count) network(s)" + result.deleted.map { "\n  \($0)" }.joined() }
            }
        }
    }
}
