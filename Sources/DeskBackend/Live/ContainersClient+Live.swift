import DeskKit
import Foundation

extension ContainersClient {
    /// The live ContainersClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        ContainersClient(
            list: { _ in throw DeskError.notBuiltYet },
            inspect: { _, _ in throw DeskError.notBuiltYet },
            start: { _, _ in throw DeskError.notBuiltYet },
            stop: { _, _ in throw DeskError.notBuiltYet },
            restart: { _, _ in throw DeskError.notBuiltYet },
            kill: { _, _ in throw DeskError.notBuiltYet },
            remove: { _, _, _ in throw DeskError.notBuiltYet },
            logs: { _, _, _ in .finished(throwing: DeskError.notBuiltYet) },
            events: { _ in .finished(throwing: DeskError.notBuiltYet) }
        )
    }
}
