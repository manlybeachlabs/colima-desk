import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the Settings window (rendered by CastleUIRender): every pane and state, drawn from fixed state.
public enum SettingsSurfaces {
    static let machines = ["default", "work"]
    static let contexts = [
        DeskContext(name: "colima", endpoint: "unix:///tmp/colima-desk-fake/default/docker.sock", isCurrent: true),
        DeskContext(name: "colima-work", endpoint: "unix:///tmp/colima-desk-fake/work/docker.sock"),
        DeskContext(name: "default", endpoint: "unix:///var/run/docker.sock"),
    ]

    static func state(_ pane: SettingsFeature.State.Pane, edit: (inout SettingsFeature.State) -> Void = { _ in }) -> SettingsFeature.State {
        var state = SettingsFeature.State(pane: pane)
        state.load = .loaded
        state.detectedColimaPath = "/opt/homebrew/bin/colima"
        state.machines = machines
        state.contexts = contexts
        state.settings = DeskSettings(launchAtLogin: true, firstRunDone: true)
        edit(&state)
        return state
    }

    @MainActor static func view(_ state: SettingsFeature.State) -> AnyView {
        let store = Store(initialState: state) { SettingsFeature() }
        // The Settings window (D-033, M43), not the old in-window page.
        return AnyView(PaletteRoot { SettingsWindowView(store: store) }.environment(\.isStaticRender, true))
    }

    static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 650, height: Double = 640, _ state: @escaping @Sendable () -> SettingsFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "settings.\(id)", scenario: scenario, width: width, height: height) { view(state()) }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("general") { state(.general) },
        surface("general-updates") {
            state(.general) {
                $0.appVersion = "0.2.1 (642)"
                $0.updates = UpdatesStatus(canUpdate: true, automaticChecks: true, automaticDownloads: true,
                                           lastCheck: Date(timeIntervalSinceReferenceDate: 818_000_000))
            }
        },
        surface("general-updates-off") {
            state(.general) {
                $0.appVersion = "0.2.1 (642)"
                $0.updates = UpdatesStatus(canUpdate: true, automaticChecks: false, automaticDownloads: true, lastCheck: nil)
            }
        },
        surface("general-dark-choice") { state(.general) { $0.settings.appearance = .dark; $0.settings.showMenuBarIcon = false; $0.settings.launchAtLogin = false } },
        surface("general-start-default-off") { state(.general) { $0.settings.startDefaultMachineOnOpen = false } },
        // settings-S25: the answer the quit question's "Don't ask again" saved shows in General > Quitting.
        surface("general-quit-keep-running") { state(.general) { $0.settings.quitWithMachinesRunning = .keepRunning } },
        surface("general-quit-stop") { state(.general) { $0.settings.quitWithMachinesRunning = .stop } },
        surface("colima-pinned") { state(.colima) { $0.settings.defaultMachine = "work" } },
        surface("general-toast") { state(.general) { $0.toast = "Could not change launch at login: Permission denied" } },
        surface("loading") { state(.general) { $0.load = .loading } },
        surface("error", scenario: .error) { state(.general) { $0.load = .failed(DeskError(.commandFailed, "The settings file could not be read", recovery: "Run with another scenario")) } },
        surface("colima") { state(.colima) },
        surface("colima-missing", scenario: .noColima) { state(.colima) { $0.detectedColimaPath = nil; $0.machines = []; $0.settings.defaultMachine = nil } },
        surface("colima-override") { state(.colima) { $0.settings.colimaPath = "/opt/tools/colima-0.9/bin/colima"; $0.settings.refreshSeconds = 15 } },
        surface("colima-long-names") {
            state(.colima) {
                $0.machines = (0..<12).map { "client-project-with-a-very-long-machine-name-\($0)" }
                $0.settings.defaultMachine = "client-project-with-a-very-long-machine-name-3"
                $0.settings.colimaPath = "/Volumes/External Disk/Developer/tools/virtualisation/colima/releases/0.9.1/bin/colima"
            }
        },
        surface("docker") { state(.docker) },
        surface("docker-switched") { state(.docker) { $0.contexts = contexts.map { var c = $0; c.isCurrent = c.name == "colima-work"; return c }; $0.toast = "docker commands now go to work." } },
        surface("docker-empty", scenario: .empty) { state(.docker) { $0.contexts = [] } },
        surface("docker-many") {
            state(.docker) { $0.contexts = (0..<30).map { DeskContext(name: "colima-machine-with-a-long-name-\($0)", endpoint: "unix:///tmp/colima-desk-fake/machine-with-a-long-name-\($0)/docker.sock", isCurrent: $0 == 4) } }
        },
    ]
}
