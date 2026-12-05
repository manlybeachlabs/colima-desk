// Copyright (c) 2026 Miro Hudak (colima-desktop, MIT). Adapted: an actor keyed by a string, so one gate serves every machine.
import Foundation

/// Runs one refresh at a time per key; calls that arrive while one runs queue a single re-run and return when it has finished.
/// A burst of Docker events or polls therefore costs at most two refreshes, never one per call.
public actor SingleFlight {
    private var running: Set<String> = []
    private var queued: Set<String> = []
    private var waiters: [String: [CheckedContinuation<Void, Never>]] = [:]

    public init() {}

    /// Runs `operation` for `key`, or queues one re-run if it already runs. Returns once the run that covers this call has finished.
    public func run(_ key: String = "", _ operation: @Sendable () async -> Void) async {
        if running.contains(key) {
            queued.insert(key)
            await withCheckedContinuation { waiters[key, default: []].append($0) }
            return
        }
        running.insert(key)
        repeat {
            queued.remove(key)
            let covered = waiters[key] ?? []
            waiters[key] = []
            await operation()
            covered.forEach { $0.resume() }
        } while queued.contains(key)
        running.remove(key)
        // Callers that queued during the last pass are covered by it.
        let remaining = waiters[key] ?? []
        waiters[key] = nil
        remaining.forEach { $0.resume() }
    }
}
