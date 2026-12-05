import ArgumentParser
import DeskBackend
import DeskKit

/// The `cdesk` root command.
public struct CDesk: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "cdesk",
        abstract: "Colima Desk on the command line."
    )

    public init() {}
}
