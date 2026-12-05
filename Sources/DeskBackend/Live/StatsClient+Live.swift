import DeskKit
import Foundation

extension StatsClient {
    /// The live StatsClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        StatsClient(
            container: { _, _ in .finished(throwing: DeskError.notBuiltYet) },
            all: { _ in .finished(throwing: DeskError.notBuiltYet) },
            machine: { _ in .finished(throwing: DeskError.notBuiltYet) }
        )
    }
}
