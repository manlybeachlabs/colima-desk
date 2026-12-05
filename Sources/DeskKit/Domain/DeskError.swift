import Foundation

/// The one error model of Colima Desk: every client, port and CLI command fails with it.
public struct DeskError: Error, Equatable, Hashable, Codable, Sendable, LocalizedError {
    public enum Code: String, Codable, Sendable, CaseIterable {
        /// A stub that a later job fills (live clients before their adapter lands).
        case notBuiltYet = "not-built-yet"
        case colimaNotInstalled = "colima-not-installed"
        case machineNotFound = "machine-not-found"
        case machineNotRunning = "machine-not-running"
        case machineExists = "machine-exists"
        case containerNotFound = "container-not-found"
        case imageNotFound = "image-not-found"
        case volumeNotFound = "volume-not-found"
        case networkNotFound = "network-not-found"
        case inUse = "in-use"
        case dockerUnreachable = "docker-unreachable"
        case kubernetesOff = "kubernetes-off"
        case kubectlMissing = "kubectl-missing"
        case commandFailed = "command-failed"
        case invalidInput = "invalid-input"
        case cancelled
        case timeout
        case permissionDenied = "permission-denied"
        case unknown
    }

    public var code: Code
    /// One sentence for the person, without a trailing period.
    public var message: String
    /// What to do about it, if anything helps.
    public var recovery: String?

    public init(_ code: Code, _ message: String, recovery: String? = nil) {
        self.code = code
        self.message = message
        self.recovery = recovery
    }

    public var errorDescription: String? { message }
    public var recoverySuggestion: String? { recovery }

    /// A live client whose adapter has not landed yet.
    public static let notBuiltYet = DeskError(.notBuiltYet, "Not built yet")

    public static func machineNotFound(_ name: String) -> DeskError {
        DeskError(.machineNotFound, "No machine named \(name)", recovery: "Choose another machine or create one")
    }

    public static func machineNotRunning(_ name: String) -> DeskError {
        DeskError(.machineNotRunning, "Machine \(name) is not running", recovery: "Start the machine first")
    }

    public static let colimaNotInstalled = DeskError(.colimaNotInstalled, "Colima is not installed", recovery: "Install it with Homebrew: brew install colima")

    /// Wraps any error as a DeskError (a DeskError stays as it is).
    public static func wrap(_ error: any Error) -> DeskError {
        if let desk = error as? DeskError { return desk }
        if error is CancellationError { return DeskError(.cancelled, "Cancelled") }
        return DeskError(.unknown, error.localizedDescription)
    }
}
