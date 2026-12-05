import DeskKit
import Foundation

extension SystemClient {
    /// The live SystemClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        SystemClient(
            colimaPath: { throw DeskError.notBuiltYet },
            hostResources: { throw DeskError.notBuiltYet }
        )
    }
}
