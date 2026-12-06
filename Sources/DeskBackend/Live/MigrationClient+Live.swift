import DeskEngine
import DeskKit
import Foundation

extension MigrationClient {
    /// The live MigrationClient: Docker Desktop found through its `desktop-linux` context (the host port reads the context store, no docker
    /// CLI), its engine only read; the machine's engine on its own socket.
    public static func live(backend: Backend) -> Self {
        MigrationClient(
            find: {
                guard let system = try? await backend.systemPort(), let contexts = try? await system.dockerContexts(),
                      let context = DockerDesktop.context(in: contexts) else { return .notInstalled }
                guard let socket = DockerDesktop.socketPath(endpoint: context.endpoint) else { return .notRunning(socket: context.endpoint) }
                return await DockerMigration.answers(DockerEngine(socketPath: socket)) ? .running(socket: socket) : .notRunning(socket: socket)
            },
            inventory: { socket in
                try await deskErrors { try await DockerMigration(source: DockerEngine(socketPath: socket), target: DockerEngine(socketPath: socket)).inventory() }
            },
            targetNames: { machine in
                let engine = try await backend.machineEngine(machine)
                return try await deskErrors { try await DockerMigration(source: engine, target: engine).targetNames() }
            },
            copy: { socket, machine, item in
                AsyncThrowingStream { continuation in
                    let task = Task {
                        do {
                            let target = try await backend.machineEngine(machine)
                            let migration = DockerMigration(source: DockerEngine(socketPath: socket), target: target)
                            try await migration.copy(item) { continuation.yield(.bytes($0)) }
                            continuation.finish()
                            await backend.refreshAfterMigration(machine, kind: item.kind)
                        } catch {
                            continuation.finish(throwing: DeskError.wrap(error))
                        }
                    }
                    continuation.onTermination = { _ in task.cancel() }
                }
            }
        )
    }
}

extension Backend {
    /// The Docker engine of a running Docker machine, on its own socket.
    func machineEngine(_ name: String) async throws(DeskError) -> DockerEngine {
        let machine = try await machine(name)
        guard machine.status == .running else { throw .machineNotRunning(name) }
        guard machine.runtime == .docker, let socket = machine.dockerSocket else { throw .dockerUnreachable(name) }
        return DockerEngine(socketPath: socket)
    }

    /// The lists the copied kind shows in, read again so the pages show what arrived.
    func refreshAfterMigration(_ machine: String, kind: MigrationKind) async {
        switch kind {
        case .images: await refreshImages(machine)
        case .volumes: await refreshVolumes(machine)
        case .containers:
            await refreshNetworks(machine)
            await refreshContainers(machine)
        }
    }
}
