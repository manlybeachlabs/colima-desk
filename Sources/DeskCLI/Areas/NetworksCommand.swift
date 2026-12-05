import ArgumentParser
import DeskKit

/// `cdesk networks`: Networks of a machine: list, create, remove, prune. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct NetworksCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "networks",
        abstract: "Networks of a machine: list, create, remove, prune."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "networks: not built yet")
        }
    }
}
