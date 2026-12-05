import ComposableArchitecture
import DeskKit
import FeatureCommands
import FeatureContainers
import FeatureFirstRun
import FeatureImages
import FeatureKubernetes
import FeatureMachines
import FeatureMenuBar
import FeatureMonitor
import FeatureNetworks
import FeatureSettings
import FeatureShell
import FeatureVolumes
import Foundation

/// Composes every page feature under the shell. The shell owns the sidebar selection and listens to the navigator; the root only adds
/// what crosses pages: the saved settings applied app-wide, the first-run screen, the menu commands of every page (one dispatch here),
/// the selection part of a navigation request, the menu bar's window and quit requests and the window count.
@Reducer
struct RootFeature {
    @ObservableState
    struct State: Equatable {
        var shell = ShellFeature.State()
        var containers = ContainersFeature.State()
        var machines = MachinesFeature.State()
        var images = ImagesFeature.State()
        var volumes = VolumesFeature.State()
        var networks = NetworksFeature.State()
        var kubernetes = KubernetesFeature.State()
        var monitor = MonitorFeature.State()
        var commands = CommandsFeature.State()
        var settings = SettingsFeature.State()
        var firstRun = FirstRunFeature.State()
        var menuBar = MenuBarFeature.State()

        /// The saved settings the app applies (appearance, menu bar icon, launch at login); nil until read.
        var appSettings: DeskSettings?
        var firstRunMode: LaunchOptions.FirstRunMode = .auto
        /// First run stepped aside for this session (it asked for the new-machine sheet, which lives on the Machines page).
        var firstRunDeferred = false
        /// The Edit sheet the navigator opened should switch Kubernetes on once it has read the machine (`edit/<machine>?kubernetes=on`).
        var editSheetKubernetesOn = false
        /// Open windows of the app (the Dock icon shows only while one is open).
        var windowCount = 0
        /// Bumped when the menu bar asks for the main window; the views open or front it.
        var openWindowRequests = 0
        /// Set when the app should end now (after the machines were stopped, when that was asked).
        var terminateRequested = false

        init(firstRunMode: LaunchOptions.FirstRunMode = .auto) { self.firstRunMode = firstRunMode }

        /// The window shows the first-run screen instead of the shell.
        var showsFirstRun: Bool {
            guard !firstRun.isFinished, !firstRunDeferred else { return false }
            switch firstRunMode {
            case .skip: return false
            case .show: return true
            case .auto: return appSettings.map { !$0.firstRunDone } ?? false
            }
        }
    }

    enum Action {
        case onAppear
        case settingsLoaded(DeskSettings)
        /// A menu item of a page's `Commands.swift` by id.
        case menuCommand(String)
        case windowAppeared
        case windowDisappeared
        case readyToTerminate
        case shell(ShellFeature.Action)
        case containers(ContainersFeature.Action)
        case machines(MachinesFeature.Action)
        case images(ImagesFeature.Action)
        case volumes(VolumesFeature.Action)
        case networks(NetworksFeature.Action)
        case kubernetes(KubernetesFeature.Action)
        case monitor(MonitorFeature.Action)
        case commands(CommandsFeature.Action)
        case settings(SettingsFeature.Action)
        case firstRun(FirstRunFeature.Action)
        case menuBar(MenuBarFeature.Action)
    }

    @Dependency(\.settingsClient) var settingsClient
    @Dependency(\.machinesClient) var machinesClient

    var body: some ReducerOf<Self> {
        Scope(state: \.shell, action: \.shell) { ShellFeature() }
        Scope(state: \.containers, action: \.containers) { ContainersFeature() }
        Scope(state: \.machines, action: \.machines) { MachinesFeature() }
        Scope(state: \.images, action: \.images) { ImagesFeature() }
        Scope(state: \.volumes, action: \.volumes) { VolumesFeature() }
        Scope(state: \.networks, action: \.networks) { NetworksFeature() }
        Scope(state: \.kubernetes, action: \.kubernetes) { KubernetesFeature() }
        Scope(state: \.monitor, action: \.monitor) { MonitorFeature() }
        Scope(state: \.commands, action: \.commands) { CommandsFeature() }
        Scope(state: \.settings, action: \.settings) { SettingsFeature() }
        Scope(state: \.firstRun, action: \.firstRun) { FirstRunFeature() }
        Scope(state: \.menuBar, action: \.menuBar) { MenuBarFeature() }
        Reduce { state, action in
            switch action {
            case .onAppear:
                let settingsClient = settingsClient
                // The listeners start here, not in the shell's view: the first-run screen and the menu bar's requests come before the shell shows.
                return .merge(
                    .send(.shell(.startListening)),
                    .send(.menuBar(.startListening)),
                    .send(.menuBar(.onAppear)),
                    .run { send in await send(.settingsLoaded((try? await settingsClient.load()) ?? DeskSettings())) }
                )

            case let .settingsLoaded(settings):
                state.appSettings = settings
                let settingsClient = settingsClient
                // Launch at login follows the saved switch (the system may have been changed behind the app's back).
                return .merge(
                    .send(.shell(.settingsApplied(defaultMachine: settings.defaultMachine, refreshSeconds: settings.refreshSeconds))),
                    .run { _ in
                        if let current = try? await settingsClient.launchAtLogin(), current != settings.launchAtLogin {
                            try? await settingsClient.setLaunchAtLogin(settings.launchAtLogin)
                        }
                    }
                )

            case .settings:
                // The Settings page saved a change: apply it app-wide.
                guard state.settings.load == .loaded, state.appSettings != state.settings.settings else { return .none }
                let settings = state.settings.settings
                state.appSettings = settings
                return .send(.shell(.settingsApplied(defaultMachine: settings.defaultMachine, refreshSeconds: settings.refreshSeconds)))

            case .firstRun(.finish):
                state.appSettings?.firstRunDone = true
                return .none

            case let .shell(.sidebarSelected(item)) where item == .pods || item == .services:
                // Both sidebar rows open the one Kubernetes page, on their own section.
                let section: KubernetesFeature.Section = item == .pods ? .pods : .services
                guard state.kubernetes.section != section else { return .none }
                return .send(.kubernetes(.selectSection(section)))

            case let .shell(.navigated(request)):
                return navigated(request, &state)

            case .machines(.sheet(.presented(.loaded))) where state.editSheetKubernetesOn:
                state.editSheetKubernetesOn = false
                return .send(.machines(.sheet(.presented(.kubernetesToggled(true)))))

            case .machines(.sheet(.dismiss)):
                state.editSheetKubernetesOn = false
                return .none

            case let .menuCommand(id):
                guard let next = RootCommands.dispatch(id, state: state) else { return .none }
                return .send(next)

            case .windowAppeared:
                state.windowCount += 1
                return .send(.menuBar(.windowCountChanged(state.windowCount)))

            case .windowDisappeared:
                state.windowCount = max(0, state.windowCount - 1)
                return .send(.menuBar(.windowCountChanged(state.windowCount)))

            case .menuBar(.quitTapped):
                // The quit question shows in the main window: bring it forward (the menu bar item may be all the person sees).
                if state.menuBar.quitQuestion { state.openWindowRequests += 1 }
                return .none

            case .menuBar(.delegate(.openWindow)):
                state.openWindowRequests += 1
                return .none

            case let .menuBar(.delegate(.terminate(stopMachines))):
                guard stopMachines else { return .send(.readyToTerminate) }
                let machinesClient = machinesClient
                return .run { send in
                    let running = ((try? await machinesClient.list()) ?? []).filter { $0.status == .running || $0.status == .starting }
                    await withTaskGroup(of: Void.self) { group in
                        for machine in running { group.addTask { try? await machinesClient.stop(machine.name) } }
                    }
                    await send(.readyToTerminate)
                }

            case .readyToTerminate:
                state.terminateRequested = true
                return .none

            default:
                return .none
            }
        }
    }

    /// The page part of a request is the shell's; the root hands the selection part to the page.
    private func navigated(_ request: NavigationRequest, _ state: inout State) -> Effect<Action> {
        // Any request from another page (the menu bar's Settings…, first run's Create) steps the first-run screen aside for this session.
        if state.showsFirstRun { state.firstRunDeferred = true }
        switch request.page {
        case .machines:
            if request.selection == FirstRunFeature.newMachineSelection {
                // First run asked for the new-machine sheet: it lives on the Machines page.
                return .send(.machines(.newMachineTapped))
            }
            // The selection forms of the Machines page: "new" (first run), "edit/<machine>" with an optional "?kubernetes=on" (the Kubernetes
            // page's Enable), or a machine name.
            if let selection = request.selection, selection.hasPrefix("edit/") {
                let rest = selection.dropFirst("edit/".count)
                let parts = rest.split(separator: "?", maxSplits: 1)
                guard let name = parts.first.map(String.init), !name.isEmpty else { return .none }
                state.editSheetKubernetesOn = parts.count > 1 && parts[1].split(separator: "&").contains("kubernetes=on")
                return .concatenate(.send(.machines(.select(name))), .send(.machines(.editTapped(name))))
            }
            if let name = request.selection { return .send(.machines(.select(name))) }
            return .none
        case .containers:
            if let id = request.selection { return .send(.containers(.selected(.container(id)))) }
            return .none
        default:
            return .none
        }
    }
}
