import DeskKit
import Foundation

extension KubeClient {
    /// The live KubeClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        KubeClient(
            namespaces: { _ in throw DeskError.notBuiltYet },
            pods: { _, _ in throw DeskError.notBuiltYet },
            services: { _, _ in throw DeskError.notBuiltYet },
            logs: { _, _, _, _ in .finished(throwing: DeskError.notBuiltYet) },
            delete: { _, _, _, _ in throw DeskError.notBuiltYet },
            portForward: { _, _, _, _, _ in throw DeskError.notBuiltYet },
            stopPortForward: { _ in throw DeskError.notBuiltYet },
            portForwards: { throw DeskError.notBuiltYet }
        )
    }
}
