import DeskEngine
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
        @Sendable func actProject<T: Sendable>(_ machine: String, _ body: @escaping @Sendable (any DockerPort) async throws -> T) async throws -> T {
            let port = try await backend.dockerPort(machine)
            let result = try await deskErrors { try await body(port) }
            await backend.refreshContainers(machine)
            return result
        }
        var client = ContainersClient(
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
            killSignal: { machine, id, signal in try await act(machine) { try await $0.kill(id, signal: signal) } },
            pause: { machine, id in try await act(machine) { try await $0.perform(.pause, on: id) } },
            unpause: { machine, id in try await act(machine) { try await $0.perform(.unpause, on: id) } },
            projectAction: { machine, project, action in try await actProject(machine) { try await $0.perform(action, project: project) } },
            removeProject: { machine, project, force in try await actProject(machine) { try await $0.remove(project: project, force: force) } },
            remove: { machine, id, force in try await act(machine) { try await $0.remove(id, force: force) } },
            logs: { machine, id, options in relay { try await backend.dockerPort(machine).logs(id, options: options) } },
            events: { machine in relay { try await backend.dockerPort(machine).events() } }
        )
        client.create = { machine, spec in
                relay { continuation in
                    let port = try await backend.dockerPort(machine)
                    for try await step in port.createContainer(spec) {
                        if case .created = step { await backend.refreshContainers(machine) }
                        continuation.yield(step)
                    }
                }
        }
        client.exposedPorts = { machine, image in
            let port = try await backend.dockerPort(machine)
            return try await deskErrors { try await port.exposedPorts(image) }
        }
        return client
    }
}

extension Backend {
    /// The defaults store of the app's own small UI memory (the Containers page's folded projects): the app's settings suite, so a private run
    /// (a fake backend, a test, a smoke run) keeps it in its private suite (`DESK_SETTINGS_SUITE`) and never in the app's standard domain.
    /// A fake backend without a private suite keeps it in a throwaway file under the temporary folder (the fake world is in memory too).
    public static func settingsDefaults(environment: [String: String] = ProcessInfo.processInfo.environment, fake: Bool) -> UserDefaults {
        if fake, (environment[PrivateRun.suiteVariable] ?? "").isEmpty {
            let path = NSTemporaryDirectory() + "colima-desk-fake-\(ProcessInfo.processInfo.processIdentifier)"
            return UserDefaults(suiteName: path) ?? .standard
        }
        return UserDefaults(suiteName: PrivateRun.settingsSuite(environment)) ?? .standard
    }
}
