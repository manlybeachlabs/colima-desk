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
            },
            kubeContexts: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.kubeContexts() }
            },
            useKube: { name in
                let system = try await backend.systemPort()
                try await deskErrors { try await system.useKubeContext(name) }
            }
        )
    }
}
