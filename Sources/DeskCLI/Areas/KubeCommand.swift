import ArgumentParser
import DeskKit

/// `cdesk kube`: Kubernetes of a machine: pods, services, logs, delete, port-forward. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct KubeCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "kube",
        abstract: "Kubernetes of a machine: pods, services, logs, delete, port-forward."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "kube: not built yet")
        }
    }
}
