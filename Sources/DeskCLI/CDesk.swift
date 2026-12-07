import ArgumentParser
import DeskKit
import Foundation

/// The `cdesk` root command: one subcommand per area (`Areas/<Area>Command.swift`), each filled by its engine job.
/// Async root: it needs the availability annotation, or ArgumentParser picks the synchronous `main()` and `--help` crashes.
@available(macOS 26, *)
public struct CDesk: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "cdesk",
        abstract: "Colima Desk's backend without a window: an internal tool for development and tests, not shipped in the app.",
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
    /// cdesk is an internal tool for development and tests (docs/cdesk.md), built by `swift build` and not shipped in the app, so it runs
    /// outside any app bundle and says "dev". Inside a bundle (never in a normal build) it would say that bundle's version and build.
    public static let current = version(info: Bundle.main.infoDictionary ?? [:])

    static func version(info: [String: Any]) -> String {
        guard let short = info["CFBundleShortVersionString"] as? String, !short.isEmpty else { return "dev" }
        if let build = info["CFBundleVersion"] as? String, !build.isEmpty, build != short { return "\(short) (\(build))" }
        return short
    }
}
