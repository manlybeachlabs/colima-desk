import ArgumentParser
import DeskKit

/// `cdesk files`: Files inside a container: list a folder, read a file. Stub until its engine job adds the subcommands.
@available(macOS 26, *)
public struct FilesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "files",
        abstract: "Files inside a container: list a folder, read a file."
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        try await Output.run(global) {
            throw DeskError(.notBuiltYet, "files: not built yet")
        }
    }
}
