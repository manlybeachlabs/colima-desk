import DeskKit
import Foundation

extension ExecClient {
    /// The live ExecClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        ExecClient(
            container: { _, _, _, _ in throw DeskError.notBuiltYet },
            machine: { _, _ in throw DeskError.notBuiltYet }
        )
    }
}
