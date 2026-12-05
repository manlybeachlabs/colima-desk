import ArgumentParser
import DeskKit

/// `cdesk machines`: Colima machines: list, start, stop, restart, create, edit, delete. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct MachinesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "machines",
        abstract: "Colima machines: list, start, stop, restart, create, edit, delete."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "machines: not built yet")
        }
    }
}
