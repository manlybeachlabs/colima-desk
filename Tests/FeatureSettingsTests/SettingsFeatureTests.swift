import CastleDesign
import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureSettings

@MainActor
private func store(_ scenario: Scenario = .busy20, state: SettingsFeature.State = SettingsFeature.State(), world: World? = nil,
                   _ extra: (inout DependencyValues) -> Void = { _ in }) -> (TestStoreOf<SettingsFeature>, World) {
    let world = world ?? World(scenario: scenario, delay: .zero)
    let store = TestStore(initialState: state) { SettingsFeature() } withDependencies: {
        world.clients.install(into: &$0)
        $0.continuousClock = ImmediateClock()
        extra(&$0)
    }
    return (store, world)
}

private let failure = DeskError(.permissionDenied, "Permission denied")

@MainActor
@Suite struct SettingsFeatureTests {
    @Test func CASE_SET_01_opensWithSavedValues() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        try? await world.clients.settings.save(DeskSettings(launchAtLogin: true, appearance: .dark, defaultMachine: "work"))
        let (store, _) = store(world: world)
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.load == .loaded)
        #expect(store.state.pane == .general)
        #expect(store.state.settings.launchAtLogin)
        #expect(store.state.settings.appearance == .dark)
        #expect(store.state.machines == ["default", "work"])
        #expect(store.state.detectedColimaPath == "/opt/homebrew/bin/colima")
        #expect(store.state.contexts.contains { $0.isCurrent })
    }

    @Test func CASE_SET_02_loadFailureThenRetry() async throws {
        let world = World(scenario: .error, delay: .zero)
        let (store, _) = store(world: world)
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loadFailed)
        guard case .failed = store.state.load else { Issue.record("expected a failed load"); return }
        await store.send(.reload) { $0.load = .loading }
        await store.receive(\.loadFailed)
        // the retry works once the world answers
        let good = World(scenario: .busy20, delay: .zero)
        store.dependencies.settingsClient = good.clients.settings
        await store.send(.reload)
        await store.receive(\.loaded)
        #expect(store.state.load == .loaded)
    }

    @Test func CASE_SET_03_launchAtLoginOn() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.general) { $0.settings.launchAtLogin = false })
        let saved = LockIsolated<[DeskSettings]>([])
        store.dependencies.settingsClient.save = { new in saved.withValue { $0.append(new) } }
        await store.send(.setLaunchAtLogin(true)) { $0.settings.launchAtLogin = true }
        await store.receive(\.saved)
        #expect(try await world.clients.settings.launchAtLogin())
        // a-rev-4-06: the feature itself saves the choice (a real login-item client does not write the settings file)
        #expect(saved.value.map(\.launchAtLogin) == [true])
    }

    @Test func CASE_SET_04_launchAtLoginFailsReverts() async throws {
        let (store, _) = store(state: SettingsSurfaces.state(.general) { $0.settings.launchAtLogin = false }) {
            $0.settingsClient.setLaunchAtLogin = { _ in throw failure }
        }
        await store.send(.setLaunchAtLogin(true)) { $0.settings.launchAtLogin = true }
        await store.receive(\.launchAtLoginFailed) {
            $0.settings.launchAtLogin = false
            $0.toast = "Could not change launch at login: Permission denied"
        }
        await store.receive(\.toastCleared) { $0.toast = nil }
    }

    @Test func CASE_SET_05_appearanceSaved() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.general))
        await store.send(.setAppearance(.dark)) { $0.settings.appearance = .dark }
        await store.receive(\.saved)
        #expect(try await world.clients.settings.load().appearance == .dark)
        await store.send(.setAppearance(.dark))   // same value: nothing happens
    }

    @Test func CASE_SET_06_menuBarIconOff() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.general))
        await store.send(.setMenuBarIcon(false)) { $0.settings.showMenuBarIcon = false }
        await store.receive(\.saved)
        #expect(try await world.clients.settings.load().showMenuBarIcon == false)
        // a failed save puts the old value back
        store.dependencies.settingsClient.save = { _ in throw failure }
        await store.send(.setMenuBarIcon(true)) { $0.settings.showMenuBarIcon = true }
        await store.receive(\.saveFailed) {
            $0.settings.showMenuBarIcon = false
            $0.toast = "Could not save the setting: Permission denied"
        }
        await store.receive(\.toastCleared) { $0.toast = nil }
    }

    @Test func CASE_SET_07_detectedPath() async throws {
        let (store, _) = store(state: SettingsSurfaces.state(.colima))
        #expect(store.state.effectiveColimaPath == "/opt/homebrew/bin/colima")
        #expect(store.state.colimaFound)
        await store.send(.selectPane(.colima))
    }

    @Test func CASE_SET_08_colimaNotFound() async throws {
        let (store, _) = store(.noColima, state: SettingsSurfaces.state(.colima) { $0.detectedColimaPath = nil })
        #expect(!store.state.colimaFound)
        await store.send(.checkColimaAgain) { $0.isCheckingColima = true }
        await store.receive(\.colimaChecked) { $0.isCheckingColima = false }
        #expect(!store.state.colimaFound)
        // Colima appears: Check Again finds it
        store.dependencies.systemClient.colimaPath = { "/opt/homebrew/bin/colima" }
        await store.send(.checkColimaAgain) { $0.isCheckingColima = true }
        await store.receive(\.colimaChecked) {
            $0.isCheckingColima = false
            $0.detectedColimaPath = "/opt/homebrew/bin/colima"
        }
        #expect(store.state.colimaFound)
    }

    @Test func CASE_SET_08_copyInstallCommand() async throws {
        let copied = LockIsolated("")
        let (store, _) = store(.noColima, state: SettingsSurfaces.state(.colima) { $0.detectedColimaPath = nil }) {
            $0.hostClient.copy = { text in copied.setValue(text) }
        }
        await store.send(.copyInstallCommand)
        await store.finish()
        #expect(copied.value == "brew install colima")
    }

    @Test func CASE_SET_09_pathOverrideAndReset() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.colima))
        await store.send(.setColimaPath("/opt/tools/colima")) { $0.settings.colimaPath = "/opt/tools/colima" }
        await store.receive(\.saved)
        #expect(store.state.effectiveColimaPath == "/opt/tools/colima")
        #expect(try await world.clients.settings.load().colimaPath == "/opt/tools/colima")
        // Saving and the new path check run at once, so .saved and .colimaChecked may arrive in either order.
        await store.send(.resetColimaPath) { $0.settings.colimaPath = nil; $0.isCheckingColima = true }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.finish()
        await store.skipReceivedActions()
        store.exhaustivity = .on
        #expect(store.state.isCheckingColima == false)
        #expect(store.state.effectiveColimaPath == "/opt/homebrew/bin/colima")
        await store.send(.setColimaPath("   "))   // blank means no override: nothing changes
    }

    @Test func CASE_SET_10_defaultMachine() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.colima))
        await store.send(.setDefaultMachine("work")) { $0.settings.defaultMachine = "work" }
        await store.receive(\.saved)
        #expect(try await world.clients.settings.load().defaultMachine == "work")
        await store.send(.setDefaultMachine(nil)) { $0.settings.defaultMachine = nil }
        await store.receive(\.saved)
    }

    /// T12, M02: "Start the default machine when Colima Desk opens" is on by default and saved when turned off.
    @Test func CASE_SET_23_startDefaultMachineSwitch() async throws {
        #expect(DeskSettings().startDefaultMachineOnOpen)
        let (store, world) = store(state: SettingsSurfaces.state(.general))
        await store.send(.setStartDefaultMachine(false)) { $0.settings.startDefaultMachineOnOpen = false }
        await store.receive(\.saved)
        #expect(try await world.clients.settings.load().startDefaultMachineOnOpen == false)
    }

    /// M09, M23, M24: the opening choice follows docker by default; the Docker pane names machines, not raw contexts.
    @Test func CASE_SET_24_dockerWords() {
        #expect(SettingsFeature.dockersChoice == "The one docker uses (recommended)")
        #expect(SettingsFeature.contextTitle("colima") == "default")
        #expect(SettingsFeature.contextTitle("colima-work") == "work")
        #expect(SettingsFeature.contextTitle("default") == "Not Colima")
        #expect(SettingsFeature.contextTitle("desktop-linux") == "Not Colima")
    }

    @Test func CASE_SET_11_refreshClamps() async throws {
        let (store, _) = store(state: SettingsSurfaces.state(.colima))
        await store.send(.setRefreshSeconds(10)) { $0.settings.refreshSeconds = 10 }
        await store.receive(\.saved)
        await store.send(.setRefreshSeconds(500)) { $0.settings.refreshSeconds = 60 }
        await store.receive(\.saved)
        await store.send(.setRefreshSeconds(0)) { $0.settings.refreshSeconds = 1 }
        await store.receive(\.saved)
    }

    @Test func CASE_SET_12_dockerContextsListed() async throws {
        let (store, _) = store(state: SettingsFeature.State(pane: .docker))
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        // busy-20: work is stopped, so it has no context (Colima removes it on stop; seen on the real tools, M4r)
        #expect(store.state.contexts.map(\.name) == ["colima", "default"])
        #expect(store.state.contexts.filter(\.isCurrent).map(\.name) == ["colima"])
        #expect(DockerContextNaming.machine(of: "colima") == "default")
        #expect(DockerContextNaming.machine(of: "colima-work") == "work")
        #expect(DockerContextNaming.machine(of: "default") == nil)
        #expect(DockerContextNaming.contextName(of: "work") == "colima-work")
    }

    @Test func CASE_SET_13_dockerSwitch() async throws {
        let (store, world) = store(state: SettingsSurfaces.state(.docker))
        store.exhaustivity = .off
        // Docker's own `default` (busy-20's stopped work has no context: Colima removes it on stop, seen on the real tools, M4r)
        await store.send(.useDockerContext("default"))
        await store.receive(\.dockerContextsLoaded)
        #expect(store.state.contexts.first(where: \.isCurrent)?.name == "default")
        #expect(store.state.toast == nil || store.state.toast == "docker commands don't use Colima now.")
        #expect(try await world.clients.context.dockerContexts().first(where: \.isCurrent)?.name == "default")
        // the current context needs no switch
        await store.send(.useDockerContext("default"))
    }

    @Test func CASE_SET_14_dockerSwitchFails() async throws {
        let (store, _) = store(state: SettingsSurfaces.state(.docker)) {
            $0.contextClient.useDocker = { _ in throw DeskError(.invalidInput, "No Docker context colima-work") }
        }
        await store.send(.useDockerContext("colima-work"))
        await store.receive(\.dockerSwitchFailed) { $0.toast = "Could not switch the Docker context: No Docker context colima-work" }
        await store.receive(\.toastCleared) { $0.toast = nil }
        #expect(store.state.contexts.first(where: \.isCurrent)?.name == "colima")
    }

    /// EV2-11: one About. Settings has no About pane (the About page has the version and Licences); its shortcuts are Command-Option-1 to 3.
    @Test func CASE_SET_15_noAboutPane() {
        #expect(SettingsFeature.State.Pane.allCases == [.general, .colima, .docker])
        #expect(SettingsFeature.State.Pane.allCases.map(\.title) == ["General", "Colima", "Docker"])
        #expect(SettingsCommands.pane(forCommand: "settings.pane.about") == nil)
    }

    /// a-rev-4-14: the page reads again every time it shows, so a machine made elsewhere is in the Default machine list.
    /// settings-S25: General > Quitting saves each choice at once (Ask every time is the default).
    @Test func CASE_SET_47_quitChoiceSavesEachValue() async throws {
        #expect(DeskSettings().quitWithMachinesRunning == .ask)
        #expect(DeskSettings.QuitMachines.allCases.map(SettingsFeature.quitMachinesWords) == ["Ask every time", "Stop the machines", "Keep them running"])
        #expect(SettingsFeature.quitMachinesTitle == "When quitting with machines running")
        let (store, world) = store(state: SettingsSurfaces.state(.general))
        for choice in [DeskSettings.QuitMachines.keepRunning, .stop, .ask] {
            await store.send(.setQuitWithMachines(choice)) { $0.settings.quitWithMachinesRunning = choice }
            await store.receive(\.saved)
            #expect(try await world.clients.settings.load().quitWithMachinesRunning == choice)
        }
        await store.send(.setQuitWithMachines(.ask))   // the same value: nothing to save
    }

    /// settings-S25: a settings file from before the choice (no key) and one with a value this version does not know both ask.
    @Test func CASE_SET_48_quitChoiceDecodesSafely() throws {
        let old = try JSONDecoder().decode(DeskSettings.self, from: Data(#"{"launchAtLogin": true, "refreshSeconds": 7}"#.utf8))
        #expect(old.quitWithMachinesRunning == .ask && old.launchAtLogin && old.refreshSeconds == 7)
        let unknown = try JSONDecoder().decode(DeskSettings.self, from: Data(#"{"quitWithMachinesRunning": "hibernate", "confirmDeletes": false}"#.utf8))
        #expect(unknown.quitWithMachinesRunning == .ask && !unknown.confirmDeletes)
        for choice in DeskSettings.QuitMachines.allCases {
            let settings = DeskSettings(quitWithMachinesRunning: choice)
            #expect(try JSONDecoder().decode(DeskSettings.self, from: JSONEncoder().encode(settings)) == settings)
        }
    }

    /// settings-S25, S20: the answer the quit question saved shows the next time Settings shows (it reads again).
    @Test func CASE_SET_49_showsWhatTheQuestionSaved() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        let (store, _) = store(world: world)
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.settings.quitWithMachinesRunning == .ask)
        var saved = try await world.clients.settings.load()
        saved.quitWithMachinesRunning = .keepRunning
        try await world.clients.settings.save(saved)
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.settings.quitWithMachinesRunning == .keepRunning)
        #expect(Set(SettingsSurfaces.surfaces.map(\.id)).isSuperset(of: ["settings.general-quit-keep-running", "settings.general-quit-stop"]))
    }

    @Test func CASE_SET_20_reloadsOnEveryAppearance() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        let (store, _) = store(world: world)
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.machines == ["default", "work"])
        try await world.clients.machines.create(MachineConfig(name: "extra"))
        await store.send(.onAppear)
        #expect(store.state.load == .loaded)      // values stay while it reads
        await store.receive(\.loaded)
        #expect(store.state.machines.contains("extra"))
    }

    @Test func CASE_SET_16_paneShortcuts() async throws {
        let (store, _) = store(state: SettingsSurfaces.state(.general))
        for pane in [SettingsFeature.State.Pane.colima, .docker, .general] {
            await store.send(.selectPane(pane)) { $0.pane = pane }
        }
        let ids = SettingsCommands.commands
        #expect(ids.map(\.id) == ["settings.pane.general", "settings.pane.colima", "settings.pane.docker"])
        #expect(ids.map(\.key) == ["1", "2", "3"])
        // a-rev-4-08: Command-Option-1 to 4 (Command-1 to 4 are the shell's pages)
        #expect(ids.allSatisfy { Set($0.modifiers) == ["command", "option"] })
        #expect(SettingsCommands.pane(forCommand: "settings.pane.docker") == .docker)
        #expect(SettingsCommands.pane(forCommand: "machines.new") == nil)
    }
}
