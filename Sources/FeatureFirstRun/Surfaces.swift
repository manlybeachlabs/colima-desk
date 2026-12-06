import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of First Run: every step and state, drawn from fixed state.
public enum FirstRunSurfaces {
    static func state(colima: String? = "/opt/homebrew/bin/colima", machines: [String] = ["default"], current: String? = "colima", edit: (inout FirstRunFeature.State) -> Void = { _ in }) -> FirstRunFeature.State {
        var state = FirstRunFeature.State()
        state.load = .loaded
        state.colimaPath = colima
        state.machines = machines
        state.contexts = [DeskContext(name: "colima", endpoint: "unix:///tmp/colima-desk-fake/default/docker.sock", isCurrent: current == "colima"),
                          DeskContext(name: "default", endpoint: "unix:///var/run/docker.sock", isCurrent: current == "default")]
        edit(&state)
        return state
    }

    @MainActor static func view(_ state: FirstRunFeature.State) -> AnyView {
        let store = Store(initialState: state) { FirstRunFeature() }
        return AnyView(PaletteRoot { FirstRunView(store: store) }.environment(\.isStaticRender, true))
    }

    static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 760, height: Double = 560, _ state: @escaping @Sendable () -> FirstRunFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "first-run.\(id)", scenario: scenario, width: width, height: height) { view(state()) }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("colima-missing", scenario: .noColima) { state(colima: nil, machines: [], current: "default") },
        surface("checking", scenario: .noColima) { state(colima: nil, machines: [], current: "default") { $0.isChecking = true } },
        surface("no-machine", scenario: .empty) { state(machines: [], current: "default") },
        surface("creating", scenario: .empty) {
            state(machines: [], current: "default") { s in
                let t0 = Date(timeIntervalSince1970: 1_000_000)
                var steps: [OperationStep] = .plan(.create, activate: true)
                steps.begin(.download, at: t0)
                s.isCreating = true
                s.createOperation = DeskOperation(kind: .create, machine: "default", progress: ["Downloading disk image…", "42% of 300 MiB"], fraction: 0.42,
                                                  state: .running, started: t0, steps: steps)
                s.now = t0.addingTimeInterval(38)
            }
        },
        surface("create-failed", scenario: .empty) {
            state(machines: [], current: "default") { $0.createError = DeskError(.commandFailed, "error starting vm: exit status 1") }
        },
        surface("docker-not-colima", scenario: .allStopped) { state(current: "default") },
        surface("docker-switch-failed", scenario: .allStopped) { state(current: "default") { $0.toast = "Could not switch the Docker context: No Docker context colima" } },
        surface("all-ready") { state() },
        surface("loading") { state { $0.load = .loading } },
        surface("error", scenario: .error) { state { $0.load = .failed(DeskError(.commandFailed, "The fake world fails every call", recovery: "Run with another scenario")) } },
    ]
}
