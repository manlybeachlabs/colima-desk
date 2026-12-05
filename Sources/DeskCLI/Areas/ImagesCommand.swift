import ArgumentParser
import DeskKit

/// `cdesk images`: Images of a machine: list, pull, remove, prune. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct ImagesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "images",
        abstract: "Images of a machine: list, pull, remove, prune."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "images: not built yet")
        }
    }
}
