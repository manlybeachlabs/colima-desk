import DeskKit
import Foundation

extension MachinesClient {
    /// The live MachinesClient over the backend. Stub: every call fails with `DeskError.notBuiltYet` until its adapter job fills it.
    public static func live(backend: Backend) -> Self {
        MachinesClient(
            list: { throw DeskError.notBuiltYet },
            details: { _ in throw DeskError.notBuiltYet },
            config: { _ in throw DeskError.notBuiltYet },
            start: { _ in throw DeskError.notBuiltYet },
            stop: { _ in throw DeskError.notBuiltYet },
            restart: { _ in throw DeskError.notBuiltYet },
            create: { _ in throw DeskError.notBuiltYet },
            edit: { _ in throw DeskError.notBuiltYet },
            delete: { _, _ in throw DeskError.notBuiltYet },
            usage: { _ in throw DeskError.notBuiltYet },
            version: { throw DeskError.notBuiltYet },
            engineInfo: { _ in throw DeskError.notBuiltYet },
            diskUsage: { _ in throw DeskError.notBuiltYet }
        )
    }
}
