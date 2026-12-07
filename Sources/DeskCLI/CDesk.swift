import ArgumentParser
import DeskKit
import Foundation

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
    /// The app's version: cdesk ships in Colima Desk.app/Contents/MacOS, so its bundle is the app's (a link to it in a bin folder
    /// resolves to the same file). Outside an app bundle (`swift run cdesk`, tests) it says "dev".
    public static let current = version(info: Bundle.main.infoDictionary ?? [:])

    static func version(info: [String: Any]) -> String {
        guard let short = info["CFBundleShortVersionString"] as? String, !short.isEmpty else { return "dev" }
        if let build = info["CFBundleVersion"] as? String, !build.isEmpty, build != short { return "\(short) (\(build))" }
        return short
    }
}
