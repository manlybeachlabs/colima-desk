import DeskKit
import Foundation

extension OperationsClient {
    /// The live OperationsClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        OperationsClient(
            updates: { .finished },
            current: { [] },
            cancel: { _ in throw DeskError.notBuiltYet }
        )
    }
}
