import DeskKit
import Foundation

extension OperationsClient {
    /// The live OperationsClient: the backend's operation queue.
    public static func live(backend: Backend) -> Self {
        OperationsClient(
            updates: { backend.queue.updates() },
            current: { await backend.queue.current },
            cancel: { id in try await backend.queue.cancel(id) }
        )
    }
}
