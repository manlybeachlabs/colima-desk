import Foundation

/// The variables and folders the host adapter reads: tests and `cdesk` run it on private homes (COLIMA_HOME, DOCKER_CONFIG,
/// KUBECONFIG and HOME of a private folder), the app on the real ones.
public struct HostEnvironment: Sendable {
    public var variables: [String: String]
    public var home: String

    public init(variables: [String: String] = ProcessInfo.processInfo.environment, home: String? = nil) {
        self.variables = variables
        self.home = home ?? variables["HOME"] ?? NSHomeDirectory()
    }

    public static var current: HostEnvironment { HostEnvironment() }

    /// `$DOCKER_CONFIG`, else `~/.docker`.
    public var dockerConfigDirectory: String {
        if let value = variables["DOCKER_CONFIG"], !value.isEmpty { return value }
        return home + "/.docker"
    }

    /// `$KUBECONFIG` (colon separated), else `~/.kube/config`.
    public var kubeConfigFiles: [String] {
        if let value = variables["KUBECONFIG"], !value.isEmpty { return value.split(separator: ":").map(String.init) }
        return [home + "/.kube/config"]
    }

    /// The folders of `PATH`.
    public var pathFolders: [String] {
        (variables["PATH"] ?? "").split(separator: ":").map(String.init)
    }
}
