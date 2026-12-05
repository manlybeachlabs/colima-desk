import ArgumentParser
import DeskKit

/// `cdesk stats`: Live resource use of containers and machines. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct StatsCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "stats",
        abstract: "Live resource use of containers and machines."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "stats: not built yet")
        }
    }
}
