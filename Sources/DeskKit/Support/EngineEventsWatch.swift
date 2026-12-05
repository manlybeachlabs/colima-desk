import Foundation

/// The machine-stopped mechanism every Docker page shares (Containers, Images, Volumes, Networks, Kubernetes): follow the machine's Docker
/// events while the page shows and reconnect until it is hidden. The stream ending means the engine went away (the machine stopped, Docker
/// restarted): `reload` runs at once, so the page shows the stopped notice, and again before each reconnect, so it shows the list when the
/// machine is back.
public enum EngineEventsWatch {
    /// A wait before the events stream is asked for again after it ended.
    public static let reconnectAfter = Duration.seconds(5)

    /// Runs until the surrounding task is cancelled. `event` runs for each Docker event; `reload` when the stream ended or before a reconnect.
    public static func follow(
        _ machine: String,
        containers: ContainersClient,
        clock: any Clock<Duration>,
        reconnectAfter: Duration = EngineEventsWatch.reconnectAfter,
        event: @Sendable () async -> Void,
        reload: @Sendable () async -> Void
    ) async throws {
        var reconnecting = false
        while !Task.isCancelled {
            if reconnecting { await reload() }
            reconnecting = true
            do { for try await _ in containers.events(machine) { await event() } } catch {}
            if Task.isCancelled { break }
            await reload()
            try await clock.sleep(for: reconnectAfter)
        }
    }
}
