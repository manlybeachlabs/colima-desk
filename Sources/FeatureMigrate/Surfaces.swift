import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Fixed states of the Migrate sheet (an offscreen render runs no effects): Docker Desktop as the fake env seeds it (scenario docker-desktop)
/// against busy-20's `default`.
public enum MigrateFixtures {
    public static let inventory = MigrationInventory(
        images: [MigrationImage(id: "sha256:a1", tags: ["nginx:1.27"], size: 192 << 20), MigrationImage(id: "sha256:a2", tags: ["postgres:16"], size: 438 << 20),
                 MigrationImage(id: "sha256:a3", tags: ["acme/store-api:1.4"], size: 96 << 20), MigrationImage(id: "sha256:a4", tags: ["alpine:3.20"], size: 8 << 20)],
        volumes: [MigrationVolume(name: "store_db-data", size: 54 << 20, labels: ["com.docker.compose.project": "store"]), MigrationVolume(name: "uploads", size: 3 << 20)],
        containers: [MigrationContainer(id: "c1", name: "store-web-1", image: "nginx:1.27", project: "store", networks: ["store_default"]),
                     MigrationContainer(id: "c2", name: "store-db-1", image: "postgres:16", project: "store", volumes: ["store_db-data"], networks: ["store_default"]),
                     MigrationContainer(id: "c3", name: "scratchpad", image: "alpine:3.20", bindPaths: ["/Users/Shared/scratch"])])
    public static let target = MigrationTargetNames(imageTags: ["nginx:1.27", "postgres:16", "alpine:3.20", "redis:7"], volumes: ["shop_db-data"], containers: ["shop-web-1"])

    public static func ready() -> MigrateFeature.State {
        var state = MigrateFeature.State(phase: .ready)
        state.socket = "/tmp/desktop/docker.sock"
        state.inventory = inventory
        state.machines = ["default", "work"]
        state.machine = "default"
        state.dockerMachine = "default"
        state.targetNames = target
        return state
    }

    public static func copying() -> MigrateFeature.State {
        var state = ready()
        state.items = state.plan.items
        state.phase = .copying
        state.outcomes[state.items[0].id] = .copied
        state.index = 1
        state.bytes = 21 << 20
        return state
    }

    public static func finished(failing name: String? = "uploads", cancelledAfter: Int? = nil) -> MigrateFeature.State {
        var state = ready()
        state.items = state.plan.items
        state.phase = .finished
        for (offset, item) in state.items.enumerated() {
            if let cancelledAfter, offset >= cancelledAfter { state.outcomes[item.id] = .notCopied; continue }
            state.outcomes[item.id] = item.name == name ? .failed("Docker Desktop could not read it (archive/tar: write too long)") : .copied
        }
        state.index = state.items.count
        return state
    }
}

/// The Migrate sheet's surfaces (rendered by CastleUIRender, light and dark).
public enum MigrateSurfaces {
    static func surface(_ name: String, height: Double = 640, detailsOpen: Set<Int> = [],
                        state: @escaping @MainActor @Sendable () -> MigrateFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "migrate.\(name)", width: 480, height: height) {
            AnyView(PaletteRoot { MigrateSheet(store: Store(initialState: state()) { MigrateFeature() }, detailsOpen: detailsOpen) }
                .environment(\.isStaticRender, true))
        }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("not-installed", height: 300) { MigrateFeature.State(phase: .notInstalled) },
        surface("not-running", height: 300) { MigrateFeature.State(phase: .notRunning) },
        surface("finding", height: 300) { MigrateFeature.State(phase: .reading) },
        surface("choose") { MigrateFixtures.ready() },
        surface("copying", height: 460) { MigrateFixtures.copying() },
        surface("done", height: 460) { MigrateFixtures.finished(failing: nil) },
        surface("failed-one", height: 560) { MigrateFixtures.finished() },
        // EV3-05: the cause in plain words, what to do, Docker's message under Details, Try Again for the failed item only.
        surface("failed-one-details", height: 600, detailsOpen: [1]) { MigrateFixtures.finished() },
        surface("cancelled", height: 520) { MigrateFixtures.finished(failing: nil, cancelledAfter: 3) },
    ]
}
