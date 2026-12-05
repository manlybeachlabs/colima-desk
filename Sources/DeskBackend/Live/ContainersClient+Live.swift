import DeskKit
import Foundation

extension ContainersClient {
    /// The live ContainersClient on the machine's Docker socket. Lists fill the store; actions read the containers again afterwards.
    public static func live(backend: Backend) -> Self {
        @Sendable func act(_ machine: String, _ body: @escaping @Sendable (any DockerPort) async throws -> Void) async throws {
            let port = try await backend.dockerPort(machine)
            try await deskErrors { try await body(port) }
            await backend.refreshContainers(machine)
        }
        return ContainersClient(
            list: { machine in
                let port = try await backend.dockerPort(machine)
                let containers = try await deskErrors { try await port.containers() }
                await backend.store.setContainers(containers, of: machine)
                return containers
            },
            inspect: { machine, id in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.inspect(id) }
            },
            start: { machine, id in try await act(machine) { try await $0.perform(.start, on: id) } },
            stop: { machine, id in try await act(machine) { try await $0.perform(.stop, on: id) } },
            restart: { machine, id in try await act(machine) { try await $0.perform(.restart, on: id) } },
            kill: { machine, id in try await act(machine) { try await $0.perform(.kill, on: id) } },
            remove: { machine, id, force in try await act(machine) { try await $0.remove(id, force: force) } },
            logs: { machine, id, options in relay { try await backend.dockerPort(machine).logs(id, options: options) } },
            events: { machine in relay { try await backend.dockerPort(machine).events() } }
        )
    }
}
