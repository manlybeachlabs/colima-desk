import DeskKit
import Foundation

extension SystemClient {
    /// The live SystemClient over the host port.
    public static func live(backend: Backend) -> Self {
        SystemClient(
            colimaPath: {
                let system = try await backend.systemPort()
                return await system.colimaPath()
            },
            hostResources: {
                let system = try await backend.systemPort()
                return try await deskErrors { try await system.hostResources() }
            }
        )
    }
}
