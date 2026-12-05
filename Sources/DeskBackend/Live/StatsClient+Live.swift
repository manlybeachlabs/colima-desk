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
                    let running = try await port.containers().filter { $0.state == .running }
                    let latest = Mutex<[String: ContainerStats]>([:])
                    let tick = backend.policy.usage
                    try await withThrowingTaskGroup(of: Void.self) { group in
                        for container in running {
                            group.addTask {
                                // One container's stream ending (it stopped) does not end the others.
                                do {
                                    for try await sample in port.stats(container.id) {
                                        latest.withLock { $0[container.id] = sample }
                                    }
                                } catch {}
                                try await Task.sleep(for: .seconds(1 << 30))
                            }
                        }
                        group.addTask {
                            while !Task.isCancelled {
                                try await Task.sleep(for: tick)
                                let samples = latest.withLock { Array($0.values) }.sorted { $0.containerID < $1.containerID }
                                continuation.yield(samples)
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
