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
        // What Colima Desk needs (D-040, T14): all missing, installing with progress, one failed, no Homebrew, only Krunkit, Krunkit skipped.
        surface("colima-missing", scenario: .noColima) { state(colima: nil, machines: [], current: "default") { $0.tools = .nothingInstalled } },
        surface("checking", scenario: .noColima) { state(colima: nil, machines: [], current: "default") { $0.tools = .nothingInstalled; $0.isChecking = true } },
        surface("tools-installing", scenario: .noColima) {
            state(colima: nil, machines: [], current: "default") { s in
                s.tools = .nothingInstalled
                var install = ToolInstall(queue: [.colima, .docker, .krunkit])
                install.status[.colima] = .installed
                install.status[.docker] = .installing
                install.lastLine[.docker] = ToolWords.sampleBrewLines(.docker)[2]
                install.log = ["$ brew install colima"] + ToolWords.sampleBrewLines(.colima) + ["$ brew install docker"] + ToolWords.sampleBrewLines(.docker).prefix(3)
                s.toolInstall = install
            }
        },
        surface("tools-output", scenario: .noColima, height: 680) {
            state(colima: nil, machines: [], current: "default") { s in
                s.tools = .nothingInstalled
                var install = ToolInstall(queue: [.colima, .docker, .krunkit])
                install.status[.colima] = .installing
                install.lastLine[.colima] = ToolWords.sampleBrewLines(.colima)[1]
                install.log = ["$ brew install colima"] + ToolWords.sampleBrewLines(.colima).prefix(2)
                s.toolInstall = install
                s.showsToolOutput = true
            }
        },
        surface("tools-failed", scenario: .noColima) {
            state(colima: "/opt/homebrew/bin/colima", machines: [], current: "default") { s in
                var report = ToolReport.nothingInstalled
                report.found[.colima] = ToolReport.Found(path: "/opt/homebrew/bin/colima", version: "0.10.3")
                report.found[.krunkit] = ToolReport.Found(path: "/opt/homebrew/bin/krunkit", version: "1.3.2")
                s.tools = report
                var install = ToolInstall(queue: [.colima, .docker, .krunkit])
                install.status = [.colima: .installed, .docker: .failed, .krunkit: .installed]
                install.errors[.docker] = "brew install docker failed (Error: docker: Failed to download resource)"
                install.running = false
                install.log = ["$ brew install docker", "==> Fetching downloads for: docker", "Error: docker: Failed to download resource"]
                s.toolInstall = install
            }
        },
        surface("tools-no-brew", scenario: .noColima) {
            state(colima: nil, machines: [], current: "default") { s in
                var report = ToolReport.nothingInstalled
                report.brewPath = nil
                s.tools = report
            }
        },
        surface("tools-krunkit-only", scenario: .empty) { state(machines: [], current: "default") { $0.tools = .krunkitMissing } },
        surface("tools-krunkit-skipped", scenario: .noColima) {
            state(colima: nil, machines: [], current: "default") { $0.tools = .nothingInstalled; $0.engine.chosen = .vz }
        },
        surface("tools-not-eligible", scenario: .noColima) {
            state(colima: nil, machines: [], current: "default") { s in
                var report = ToolReport.nothingInstalled
                report.krunkitEligible = false
                s.tools = report
            }
        },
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
