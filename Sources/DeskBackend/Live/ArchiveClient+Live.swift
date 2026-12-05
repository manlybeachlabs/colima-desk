import DeskKit
import Foundation

extension ArchiveClient {
    /// The live ArchiveClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        ArchiveClient(
            list: { _, _, _ in throw DeskError.notBuiltYet },
            read: { _, _, _, _ in throw DeskError.notBuiltYet }
        )
    }
}
