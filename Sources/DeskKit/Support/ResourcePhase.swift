import Foundation

/// What a resource page shows of its list, with quiet reloads: a background reload (events, recheck, appear) never shows Loading
/// over what is on screen, and Docker going away while the machine stops is not an error.
public enum ResourcePhase<Value: Equatable & Sendable>: Equatable, Sendable {
    case idle
    case loading
    case loaded(Value)
    case failed(DeskError)

    /// Why a load starts.
    public enum Trigger: Equatable, Sendable {
        /// The picked machine changed: what is shown belongs to another machine.
        case machineChanged
        /// An events reload, a recheck or a timer.
        case background
        /// The page appeared.
        case appear
    }

    /// Loading shows only when a load from nothing takes longer than this.
    public static var showLoadingAfter: Duration { .milliseconds(300) }

    /// A `dockerUnreachable` this soon after the first one, while the machine still reads as running, keeps what is shown
    /// (the shell's next machines read sees the stop).
    public static var quietAfterStop: TimeInterval { 10 }

    /// Starts a load. A machine change drops what is shown. Returns true when the page should show Loading after `showLoadingAfter`
    /// (call `showLoadingIfStillIdle()` then): only for a load from nothing (`idle`), never for a background reload.
    public mutating func beginLoad(trigger: Trigger) -> Bool {
        switch trigger {
        case .machineChanged:
            self = .idle
            return true
        case .appear:
            return self == .idle
        case .background:
            return false
        }
    }

    /// The delayed Loading: shows only if nothing came in meanwhile.
    public mutating func showLoadingIfStillIdle() {
        if self == .idle { self = .loading }
    }

    /// Takes a load's result.
    /// - A success shows the value.
    /// - A `dockerUnreachable` while the engine is not running keeps what is shown (the engine-off state speaks instead).
    /// - A `dockerUnreachable` while the engine reads as running keeps what is shown for `quietAfterStop` seconds from the first one
    ///   (`unreachableSince` remembers it; a success clears it); after that it is an error.
    /// - Any other failure shows the error.
    public mutating func apply(_ result: Result<Value, DeskError>, engine: EngineState, now: Date, unreachableSince: inout Date?) {
        switch result {
        case let .success(value):
            unreachableSince = nil
            self = .loaded(value)
        case let .failure(error) where error.code == .dockerUnreachable:
            guard engine.isRunning else {
                if self == .loading { self = .idle }
                return
            }
            let since = unreachableSince ?? now
            unreachableSince = since
            if now.timeIntervalSince(since) < Self.quietAfterStop {
                if self == .loading { self = .idle }
                return
            }
            self = .failed(error)
        case let .failure(error):
            unreachableSince = nil
            self = .failed(error)
        }
    }

    /// `apply` without the grace for a stop the shell has not seen yet.
    public mutating func apply(_ result: Result<Value, DeskError>, engine: EngineState) {
        var since: Date? = .distantPast
        apply(result, engine: engine, now: .distantFuture, unreachableSince: &since)
    }

    /// The value shown, if any.
    public var value: Value? {
        if case let .loaded(value) = self { return value }
        return nil
    }

    public var isLoading: Bool { self == .loading }
}
