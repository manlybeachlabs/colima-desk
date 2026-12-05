import DeskKit
import Foundation
import Testing

private actor Log {
    var items: [String] = []
    var connects = 0
    func add(_ s: String) { items.append(s) }
    func connect() -> Int { connects += 1; return connects }
}

@Suite struct EngineEventsWatchTests {
    /// The stream ends (machine stopped): reload at once, wait, reload again before the reconnect, then follow the new stream.
    @Test func reloadsWhenTheStreamEndsAndBeforeEachReconnect() async throws {
        let log = Log()
        var containers = ContainersClient()
        containers.events = { machine in
            AsyncThrowingStream { continuation in
                Task {
                    let n = await log.connect()
                    await log.add("connect \(machine) #\(n)")
                    if n == 1 { continuation.finish() } else { continuation.finish(throwing: DeskError.machineNotRunning(machine)) }
                }
            }
        }
        let task = Task {
            try await EngineEventsWatch.follow("default", containers: containers, clock: ContinuousClock(), reconnectAfter: .milliseconds(1),
                                               event: { await log.add("event") }, reload: { await log.add("reload") })
        }
        for _ in 0..<500 {
            if await log.items.count >= 6 { break }
            try await Task.sleep(for: .milliseconds(10))
        }
        task.cancel()
        let items = await log.items
        #expect(Array(items.prefix(6)) == ["connect default #1", "reload", "reload", "connect default #2", "reload", "reload"])
    }
}
