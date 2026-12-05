import DeskKit
import Foundation

extension ContextClient {
    /// The live ContextClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        ContextClient(
            dockerContexts: { throw DeskError.notBuiltYet },
            useDocker: { _ in throw DeskError.notBuiltYet },
            kubeContexts: { throw DeskError.notBuiltYet },
            useKube: { _ in throw DeskError.notBuiltYet }
        )
    }
}
