import DeskKit
@testable import DeskCLI

/// `CLIRuntime.make` is one global: tests that replace it take turns here (suites run in parallel with each other).
actor RuntimeLock {
    static let shared = RuntimeLock()
    private var busy = false
    private var waiters: [CheckedContinuation<Void, Never>] = []

    func with<T: Sendable>(_ clients: DeskClients, _ body: @Sendable () async throws -> T) async rethrows -> T {
        if busy { await withCheckedContinuation { waiters.append($0) } }
        busy = true
        let saved = CLIRuntime.make
        CLIRuntime.make = { clients }
        defer {
            CLIRuntime.make = saved
            if waiters.isEmpty { busy = false } else { waiters.removeFirst().resume() }
        }
        return try await body()
    }
}
