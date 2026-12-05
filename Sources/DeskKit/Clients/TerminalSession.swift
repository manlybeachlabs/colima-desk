import Foundation

/// An interactive terminal: a shell in a machine or an exec process in a container. DeskTerminal draws it; the backend and the fake world make it.
public protocol TerminalSession: Sendable {
    /// Raw terminal output. Finishes when the process exits or the session closes.
    var output: AsyncThrowingStream<[UInt8], any Error> { get }
    /// Sends keyboard input.
    func write(_ bytes: [UInt8]) async throws
    /// Resizes the pseudo terminal.
    func resize(_ size: TerminalSize) async throws
    /// The exit code once the process has ended; nil while it runs.
    func exitCode() async -> Int32?
    /// Ends the session.
    func close() async
}
