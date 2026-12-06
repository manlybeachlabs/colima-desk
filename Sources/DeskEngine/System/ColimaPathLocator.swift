import Foundation

/// Finds the `colima` executable: `COLIMA_PATH` (dev and test runs), the path the person chose in Settings, the folders of PATH, then Homebrew's.
public struct ColimaPathLocator: Sendable {
    public var environment: HostEnvironment
    public var isExecutable: @Sendable (String) -> Bool

    public init(environment: HostEnvironment = .current, isExecutable: @escaping @Sendable (String) -> Bool = { FileManager.default.isExecutableFile(atPath: $0) }) {
        self.environment = environment
        self.isExecutable = isExecutable
    }

    public static let homebrewFolders = ["/opt/homebrew/bin", "/usr/local/bin"]

    /// True when the environment pins Colima: COLIMA_PATH is set (even to a missing file) or DESK_NO_DEFAULT_COLIMA=1.
    /// Then the default folders (Homebrew) are never tried, so tests and fakes never reach a real colima.
    public static func noDefaultColima(_ variables: [String: String]) -> Bool {
        variables["COLIMA_PATH"] != nil || variables["DESK_NO_DEFAULT_COLIMA"] == "1"
    }

    public func findColima(chosen: String?) -> String? {
        var candidates: [String] = []
        // COLIMA_PATH pins Colima to that one file (dev and test runs): a missing file means "not installed", never a colima
        // found on PATH (PATH of a developer's shell holds Homebrew's real colima).
        if let override = environment.variables["COLIMA_PATH"], !override.isEmpty { return isExecutable(override) ? override : nil }
        if let chosen, !chosen.isEmpty { candidates.append((chosen as NSString).expandingTildeInPath) }
        let pinned = Self.noDefaultColima(environment.variables)
        for folder in environment.pathFolders + (pinned ? [] : Self.homebrewFolders) { candidates.append(folder + "/colima") }
        return candidates.first(where: isExecutable)
    }
}
