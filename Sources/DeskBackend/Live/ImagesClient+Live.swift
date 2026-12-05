import DeskKit
import Foundation

extension ImagesClient {
    /// The live ImagesClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        ImagesClient(
            list: { _ in throw DeskError.notBuiltYet },
            pull: { _, _ in .finished(throwing: DeskError.notBuiltYet) },
            remove: { _, _, _ in throw DeskError.notBuiltYet },
            prune: { _, _ in throw DeskError.notBuiltYet }
        )
    }
}
