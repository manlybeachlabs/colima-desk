import Dependencies
import DependenciesMacros
import Foundation

/// Interactive terminals: a process in a container or a shell in a machine.
/// `liveValue` is set by the app root from DeskBackend (`ExecClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ExecClient: Sendable {
    /// Starts `command` (e.g. `["/bin/sh"]`) with a TTY in a container.
    public var container: @Sendable (_ machine: String, _ id: String, _ command: [String], _ size: TerminalSize) async throws -> any TerminalSession
    /// Opens a shell in the machine (`colima ssh`).
    public var machine: @Sendable (_ name: String, _ size: TerminalSize) async throws -> any TerminalSession
}

extension ExecClient: TestDependencyKey {
    public static let testValue = ExecClient()
    public static var previewValue: ExecClient { PreviewWorld.value(ExecClient.self) ?? ExecClient() }
}

extension DependencyValues {
    public var execClient: ExecClient {
        get { self[ExecClient.self] }
        set { self[ExecClient.self] = newValue }
    }
}
