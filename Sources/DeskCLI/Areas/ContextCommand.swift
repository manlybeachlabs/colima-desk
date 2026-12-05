import ArgumentParser
import DeskBackend
import DeskKit
import Foundation

/// `cdesk context`: Docker and Kubernetes contexts: show and switch. Reads and writes `$DOCKER_CONFIG` and `$KUBECONFIG` only.
@available(macOS 26, *)
public struct ContextCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "context",
        abstract: "Docker and Kubernetes contexts: show and switch.",
        subcommands: [Show.self, Use.self]
    )

    /// The client of the backend (`CLIRuntime.make`; tests replace it).
    static func client() -> ContextClient { CLIRuntime.make().context }

    /// Colima's context of a machine: DeskEngine's ContextNames rule, through the backend.
    static func contextName(forMachine machine: String) -> String { Backend.kubeContext(of: machine) }

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Show.show(global)
    }

    struct Listing: Encodable {
        var docker: [DeskContext]
        var kube: [DeskContext]
        var dockerCurrent: String
        var kubeCurrent: String?
    }

    struct Switched: Encodable {
        var machine: String
        var docker: String
        var kube: String?
    }

    public struct Show: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "show", abstract: "Show the current Docker and Kubernetes context and every context.")
        @OptionGroup public var global: GlobalOptions
        public init() {}

        public func run() async throws { try await Self.show(global) }

        static func show(_ global: GlobalOptions) async throws {
            try await Output.run(global) {
                let client = ContextCommand.client()
                let docker = try await client.dockerContexts()
                let kube = try await client.kubeContexts()
                let listing = Listing(docker: docker, kube: kube, dockerCurrent: docker.first(where: \.isCurrent)?.name ?? "default",
                                      kubeCurrent: kube.first(where: \.isCurrent)?.name)
                Output.print(listing, global) {
                    var rows = docker.map { ["docker", $0.name, $0.isCurrent ? "*" : "", $0.endpoint] }
                    rows += kube.map { ["kubernetes", $0.name, $0.isCurrent ? "*" : "", $0.endpoint] }
                    return Output.table(["KIND", "NAME", "CURRENT", "ENDPOINT"], rows)
                }
            }
        }
    }

    public struct Use: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "use", abstract: "Switch Docker (and Kubernetes) to a machine's context.")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "The machine name, e.g. default or work.") public var machine: String
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let clients = CLIRuntime.make()
                let client = clients.context
                let name = ContextCommand.contextName(forMachine: machine)
                guard try await clients.machines.list().contains(where: { $0.name == machine }) else {
                    throw DeskError.machineNotFound(machine)
                }
                guard try await client.dockerContexts().contains(where: { $0.name == name }) else {
                    throw DeskError(.commandFailed, "Machine \(machine) has no Docker context yet", recovery: "Start it once, then try again")
                }
                // Read where Docker is before it moves: that is where a failed Kubernetes switch puts it back.
                let previous = try? await client.dockerContexts().first(where: \.isCurrent)?.name
                try await client.useDocker(name)
                var kubeName: String?
                if try await client.kubeContexts().contains(where: { $0.name == name }) {
                    do { try await client.useKube(name) } catch {
                        // Half done is worse than not done: put Docker back where it was.
                        if let previous { try? await client.useDocker(previous) }
                        throw error
                    }
                    kubeName = name
                }
                let switched = Switched(machine: machine, docker: name, kube: kubeName)
                Output.print(switched, global) {
                    "Docker context: \(name)" + (kubeName.map { "\nKubernetes context: \($0)" } ?? "")
                }
            }
        }
    }
}
