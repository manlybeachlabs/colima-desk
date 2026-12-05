import ArgumentParser
import DeskKit

/// `cdesk containers`: Containers of a machine: list, inspect, start, stop, restart, kill, remove, logs, exec. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct ContainersCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "containers",
        abstract: "Containers of a machine: list, inspect, start, stop, restart, kill, remove, logs, exec."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "containers: not built yet")
        }
    }
}
