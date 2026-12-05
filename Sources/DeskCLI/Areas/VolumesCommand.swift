import ArgumentParser
import DeskKit

/// `cdesk volumes`: Volumes of a machine: list, create, remove, prune. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct VolumesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "volumes",
        abstract: "Volumes of a machine: list, create, remove, prune."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "volumes: not built yet")
        }
    }
}
