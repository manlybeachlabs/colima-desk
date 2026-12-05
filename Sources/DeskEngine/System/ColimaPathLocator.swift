// Adapted from colimabar (MIT): findColimaPath.
import Foundation

/// Finds the `colima` executable: the path the person chose in Settings, `COLIMA_PATH`, the folders of PATH, then Homebrew's.
public struct ColimaPathLocator: Sendable {
    public var environment: HostEnvironment
    public var isExecutable: @Sendable (String) -> Bool

    public init(environment: HostEnvironment = .current, isExecutable: @escaping @Sendable (String) -> Bool = { FileManager.default.isExecutableFile(atPath: $0) }) {
        self.environment = environment
        self.isExecutable = isExecutable
    }

    public static let homebrewFolders = ["/opt/homebrew/bin", "/usr/local/bin"]

    public func findColima(chosen: String?) -> String? {
        var candidates: [String] = []
        if let chosen, !chosen.isEmpty { candidates.append((chosen as NSString).expandingTildeInPath) }
        if let override = environment.variables["COLIMA_PATH"], !override.isEmpty { candidates.append(override) }
        for folder in environment.pathFolders + Self.homebrewFolders { candidates.append(folder + "/colima") }
        return candidates.first(where: isExecutable)
    }
}
