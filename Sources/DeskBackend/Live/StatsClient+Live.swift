import DeskKit
import Foundation
import Synchronization

extension StatsClient {
    /// The live StatsClient: Docker's stats stream per container; every running container merged into one array per tick; the
    /// machine's usage probe every few seconds.
    public static func live(backend: Backend) -> Self {
        StatsClient(
            container: { machine, id in relay { try await backend.dockerPort(machine).stats(id) } },
            all: { machine in
                relay { continuation in
                    let port = try await backend.dockerPort(machine)
                    let board = StatsBoard(port: port)
                    defer { board.stop() }
                    try await board.reconcile()
                    let tick = backend.policy.usage
                    try await withThrowingTaskGroup(of: Void.self) { group in
                        // Containers that start or stop change the set: the list is read again on each such event.
                        group.addTask {
                            do {
                                for try await event in port.events() where StatsBoard.changesRunning(event) { try await board.reconcile() }
                            } catch is CancellationError {
                                return
                            } catch {}
                            try await Task.sleep(for: .seconds(1 << 30))
                        }
                        group.addTask {
                            while !Task.isCancelled {
                                try await Task.sleep(for: tick)
                                continuation.yield(board.samples())
                            }
                        }
                        try await group.next()
                        group.cancelAll()
                    }
                }
            },
            machine: { name in
                relay { continuation in
                    let colima = try await backend.colimaPort()
                    let interval = backend.policy.usage
                    while !Task.isCancelled {
                        let machine = try await backend.machine(name)
                        guard machine.status == .running else { throw DeskError.machineNotRunning(name) }
                        continuation.yield(try await colima.usage(name))
                        try await Task.sleep(for: interval)
                    }
                }
            }
        )
    }
}

/// The running containers of a machine and the stats stream of each: `reconcile` starts streams for new containers and drops the ones that stopped.
final class StatsBoard: Sendable {
    private struct State {
        var latest: [String: ContainerStats] = [:]
        var tasks: [String: (token: UUID, task: Task<Void, Never>)] = [:]
    }
    private let port: any DockerPort
    private let state = Mutex(State())

    init(port: any DockerPort) { self.port = port }

    /// Events after which the list of running containers may differ.
    static func changesRunning(_ event: ContainerEvent) -> Bool {
        event.type == "container" && ["start", "die", "stop", "kill", "destroy", "restart"].contains(event.action)
    }

    func reconcile() async throws {
        let running = Set(try await port.containers().filter { $0.state == .running }.map(\.id))
        state.withLock { state in
            for (id, entry) in state.tasks where !running.contains(id) {
                entry.task.cancel()
                state.tasks[id] = nil
                state.latest[id] = nil
            }
            for id in running where state.tasks[id] == nil {
                let token = UUID()
                let port = port
                let task = Task { [self] in
                    // One container's stream ending (it stopped) does not end the others.
                    do {
                        for try await sample in port.stats(id) { put(id, sample, token) }
                    } catch {}
                    finished(id, token)
                }
                state.tasks[id] = (token, task)
            }
        }
    }

    private func put(_ id: String, _ sample: ContainerStats, _ token: UUID) {
        state.withLock { if $0.tasks[id]?.token == token { $0.latest[id] = sample } }
    }

    private func finished(_ id: String, _ token: UUID) {
        state.withLock { state in
            guard state.tasks[id]?.token == token else { return }
            state.tasks[id] = nil
            state.latest[id] = nil
        }
    }

    func samples() -> [ContainerStats] { state.withLock { Array($0.latest.values) }.sorted { $0.containerID < $1.containerID } }

    func stop() { state.withLock { for entry in $0.tasks.values { entry.task.cancel() }; $0.tasks = [:] } }
}
