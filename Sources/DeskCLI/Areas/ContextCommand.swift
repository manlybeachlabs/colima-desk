import ArgumentParser
import DeskKit

/// `cdesk context`: Docker and Kubernetes contexts: show and switch. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct ContextCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "context",
        abstract: "Docker and Kubernetes contexts: show and switch."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "context: not built yet")
        }
    }
}
