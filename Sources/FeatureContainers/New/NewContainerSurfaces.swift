import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Snapshot surfaces of the New Container sheet (r5 §5.2): empty, filled, name taken, pulling, start failed. The Containers page list adds
/// `NewContainerSurfaces.surfaces` to its own.
public enum NewContainerSurfaces {
    static func id(_ n: Int) -> UUID { UUID(uuidString: String(format: "00000000-0000-0000-0000-%012d", n))! }

    static var filled: NewContainerFeature.State {
        var state = NewContainerFeature.State(machine: "default", image: "postgres:17")
        state.name = "db"
        state.restartIndex = 2
        state.ports = [.init(id: id(1), host: "5432", container: "5432")]
        state.env = [.init(id: id(2), key: "POSTGRES_PASSWORD", value: "example")]
        state.volumes = [.init(id: id(3), source: "db-data", target: "/var/lib/postgresql/data")]
        return state
    }

    @MainActor public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "containers.new-empty", width: 480, height: 760) { sheet(.init(machine: "default")) },
        SnapshotSurface(id: "containers.new-filled", width: 480, height: 760) { sheet(filled) },
        SnapshotSurface(id: "containers.new-name-taken", width: 480, height: 760) {
            var state = filled
            state.name = "web"
            state.nameTaken = NewContainerText.nameTaken("web", machine: "default")
            return sheet(state)
        },
        SnapshotSurface(id: "containers.new-pulling", width: 480, height: 760) {
            var state = filled
            state.phase = .pulling(current: 34_000_000, total: 120_000_000)
            return sheet(state)
        },
        SnapshotSurface(id: "containers.new-failed", width: 480, height: 820) {
            var state = filled
            state.phase = .startFailed(containerID: "c1", message: "Bind for 0.0.0.0:5432 failed: port is already allocated")
            return sheet(state)
        },
    ]

    @MainActor static func sheet(_ state: NewContainerFeature.State) -> AnyView {
        let store = Store(initialState: state) { NewContainerFeature() } withDependencies: {
            $0.containersClient.exposedPorts = { _, _ in [] }
            $0.imagesClient.search = { _, _ in [] }
        }
        return AnyView(PaletteRoot { NewContainerSheet(store: store) }.environment(\.isStaticRender, true))
    }
}
