import DeskKit
import Foundation

extension VolumesClient {
    /// The live VolumesClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        VolumesClient(
            list: { _ in throw DeskError.notBuiltYet },
            create: { _, _ in throw DeskError.notBuiltYet },
            remove: { _, _, _ in throw DeskError.notBuiltYet },
            prune: { _ in throw DeskError.notBuiltYet }
        )
    }
}
