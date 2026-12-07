import DeskKit
import Foundation

extension ContextClient {
    /// The live ContextClient: Docker and Kubernetes contexts read and switched through the host port (no docker CLI).
    public static func live(backend: Backend) -> Self {
        ContextClient(
            dockerContexts: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.dockerContexts() }
            },
            useDocker: { name in
                let system = try await backend.systemPort()
                try await deskErrors { try await system.useDockerContext(name) }
                // Every switch the app or cdesk makes is the person's choice (T7): a Colima machine is kept across its stops; any other
                // context clears it (Colima Desk keeps only Colima machines as docker's target).
                await system.setDockerChoice(DockerContextNaming.machine(of: name) != nil ? name : nil)
            },
            kubeContexts: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.kubeContexts() }
            },
            useKube: { name in
                let system = try await backend.systemPort()
                try await deskErrors { try await system.useKubeContext(name) }
            },
            chosenDocker: { await backend.system?.dockerChoice() },
            rememberDocker: { name in await backend.system?.setDockerChoice(name) },
            restoreMachineContext: { machine in
                let system = try await backend.systemPort()
                try await deskErrors { try await system.restoreColimaContext(MachinesClient.canonical(machine)) }
            }
        )
    }
}
