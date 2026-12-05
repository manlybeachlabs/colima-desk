import ArgumentParser
import DeskKit

/// The `cdesk` root command: one subcommand per area (`Areas/<Area>Command.swift`), each filled by its engine job.
/// Async root: it needs the availability annotation, or ArgumentParser picks the synchronous `main()` and `--help` crashes.
@available(macOS 26, *)
public struct CDesk: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "cdesk",
        abstract: "Colima Desk on the command line: machines, containers, images, volumes, networks, stats, files, Kubernetes and contexts.",
        version: CDeskVersion.current,
        subcommands: CDesk.areas
    )

    /// Every area, in the order `--help` lists them.
    public static let areas: [any ParsableCommand.Type] = [
        MachinesCommand.self, ContainersCommand.self, ImagesCommand.self, VolumesCommand.self, NetworksCommand.self,
        StatsCommand.self, FilesCommand.self, KubeCommand.self, ContextCommand.self,
    ]

    @OptionGroup public var global: GlobalOptions

    public init() {}
}

public enum CDeskVersion {
    public static let current = "0.1.0"
}
