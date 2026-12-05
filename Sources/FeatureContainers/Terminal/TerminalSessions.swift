import Dependencies
import DeskKit
import Foundation

/// Holds the open `TerminalSession`s by id, so reducers (whose state must stay a plain value) can write to and close them.
public final class TerminalSessions: @unchecked Sendable {
    private let lock = NSLock()
    private var sessions: [UUID: any TerminalSession] = [:]
    public init() {}

    public func set(_ id: UUID, _ session: any TerminalSession) { lock.withLock { sessions[id] = session } }
    public func get(_ id: UUID) -> (any TerminalSession)? { lock.withLock { sessions[id] } }
    public func remove(_ id: UUID) -> (any TerminalSession)? { lock.withLock { sessions.removeValue(forKey: id) } }
}

extension TerminalSessions: DependencyKey {
    public static let liveValue = TerminalSessions()
    public static let testValue = TerminalSessions()
    public static let previewValue = TerminalSessions()
}

extension DependencyValues {
    public var terminalSessions: TerminalSessions {
        get { self[TerminalSessions.self] }
        set { self[TerminalSessions.self] = newValue }
    }
}
