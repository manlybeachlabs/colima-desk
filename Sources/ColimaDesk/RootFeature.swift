import ComposableArchitecture
import DeskKit
import FeatureAbout
import FeatureCommands
import FeatureContainers
import FeatureFirstRun
import FeatureImages
import FeatureKubernetes
import FeatureMachines
import FeatureMenuBar
import FeatureMigrate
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
        var about = AboutFeature.State()
        var settings = SettingsFeature.State()
        var firstRun = FirstRunFeature.State()
        var menuBar = MenuBarFeature.State()
        /// The menu bar's Logs or Terminal of a container the Containers page has not listed yet (another machine, the window just opened):
        /// opened on that tab as soon as the page lists it.
        var menuBarContainerTab: MenuBarContainerTab?
        /// File > Migrate from Docker Desktop… (D-042): the sheet over the main window.
        @Presents var migrate: MigrateFeature.State?

        /// The saved settings the app applies (appearance, menu bar icon, launch at login); nil until read.
        var appSettings: DeskSettings?
        var firstRunMode: LaunchOptions.FirstRunMode = .auto
        /// First run stepped aside for this session (it asked for the new-machine sheet, which lives on the Machines page).
        var firstRunDeferred = false
        /// The Edit sheet the navigator opened should switch Kubernetes on once it has read the machine (`edit/<machine>?kubernetes=on`).
        var editSheetKubernetesOn = false
        /// Bumped when Settings was asked for (sidebar row, Command comma, the menu bar's Settings…): the views open the Settings window.
        var settingsWindowRequests = 0
        /// The Settings window is the key window: its pane commands (Command-Option-1 to 4) are on, the page commands off (D-033).
        var settingsWindowIsKey = false
        /// The page the main window showed before Settings was asked for: Settings is its own window (D-033), the page stays.
        var pageBeforeSettings: SidebarItem = .containers
        /// Open windows of the app (the Dock icon shows only while one is open).
        var windowCount = 0
        /// The main window is hidden (the app hidden, or the window in the Dock).
        var windowHidden = false
        /// Someone can see the window: the live backend polls fast and follows events only then (`LiveViewerClient`).
        var isViewing: Bool { windowCount > 0 && !windowHidden }
        /// Bumped when the menu bar asks for the main window; the views open or front it.
        var openWindowRequests = 0
        /// The last Open in New Window request (parity C11) and a count, so the same item twice opens (or fronts) its window twice.
        var itemWindowRequest: ItemWindowRef?
        var itemWindowRequests = 0
        /// Set when the app should end now (after the machines were stopped, when that was asked).
        var terminateRequested = false

        /// Start on open from the launch flag (`--start-default`), or nil: the saved setting decides (`LaunchOptions.startDefaultRule`).
        var startDefaultRule: Bool?

        init(firstRunMode: LaunchOptions.FirstRunMode = .auto, startDefaultRule: Bool? = nil) {
            self.firstRunMode = firstRunMode
            self.startDefaultRule = startDefaultRule
            // The shell waits for the settings before it says a machine is stopped: start on open may start it.
            shell.openStart = .waitingForSettings
            // The status menu's Help submenu before the build's project home is read (`syncItemWindow` keeps it in step).
            menuBar.helpItems = HelpItem.shown(project: nil).map { MenuBarHelpItem(id: $0.commandID, title: $0.title) }
        }

        /// Start on open in force once the settings are read: the flag, else the setting; never while first run shows (it has its own steps).
        var startsDefaultOnOpen: Bool {
            guard !showsFirstRun else { return false }
            return startDefaultRule ?? appSettings?.startDefaultMachineOnOpen ?? false
        }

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
        /// The Settings window became or stopped being the key window.
        case settingsWindowKeyChanged(Bool)
        case windowAppeared
        case windowDisappeared
        /// The app was hidden or shown again, or the main window went to the Dock or came back.
        case windowVisibilityChanged(Bool)
        case readyToTerminate
        /// Open in New Window (File ⌘I, the toolbar button): the selected item in its own window.
        case openInNewWindow
        case shell(ShellFeature.Action)
        case containers(ContainersFeature.Action)
        case machines(MachinesFeature.Action)
        case images(ImagesFeature.Action)
        case volumes(VolumesFeature.Action)
        case networks(NetworksFeature.Action)
        case kubernetes(KubernetesFeature.Action)
        case monitor(MonitorFeature.Action)
        case commands(CommandsFeature.Action)
        case about(AboutFeature.Action)
        /// The app menu's About Colima Desk (D-041): the main window, in front, on the About page.
        case aboutMenuTapped
        /// The app menu's Check for Updates… (T10): Sparkle's window (the menu bar's item calls `UpdatesClient.checkForUpdates` itself).
        case checkForUpdatesMenuTapped
        /// File > Migrate from Docker Desktop… (D-042, parity C17): the main window, in front, with the Migrate sheet.
        case migrateMenuTapped
        case migrate(PresentationAction<MigrateFeature.Action>)
        case settings(SettingsFeature.Action)
        case firstRun(FirstRunFeature.Action)
        case menuBar(MenuBarFeature.Action)
    }

    @Dependency(\.settingsClient) var settingsClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.liveViewer) var liveViewer
    @Dependency(\.updatesClient) var updatesClient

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
        Scope(state: \.about, action: \.about) { AboutFeature() }
        Scope(state: \.settings, action: \.settings) { SettingsFeature() }
        Scope(state: \.firstRun, action: \.firstRun) { FirstRunFeature() }
        Scope(state: \.menuBar, action: \.menuBar) { MenuBarFeature() }
        Reduce { state, _ in
            Self.syncItemWindow(&state)
            return .none
        }
        Reduce { state, action in
            // Settings is its own window (D-033): whatever chose the Settings row, the main window keeps its page and the window opens.
            if state.shell.selection == .settings {
                state.shell.selection = state.pageBeforeSettings
                state.settingsWindowRequests += 1
            } else {
                state.pageBeforeSettings = state.shell.selection
            }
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
                    .send(.shell(.startOnOpenDecided(state.startsDefaultOnOpen))),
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

            case .aboutMenuTapped:
                state.shell.selection = .about
                state.openWindowRequests += 1
                return .none

            case .checkForUpdatesMenuTapped:
                let updatesClient = updatesClient
                return .run { _ in await updatesClient.checkForUpdates() }

            case .containers(.delegate(.migrate)):
                // The Containers empty state's "Migrate from Docker Desktop…": the same sheet as the File menu item.
                return .send(.migrateMenuTapped)

            case .migrateMenuTapped:
                if state.migrate == nil { state.migrate = MigrateFeature.State() }
                state.openWindowRequests += 1
                return .none

            case .migrate(.presented(.delegate(.close))):
                state.migrate = nil
                return .none

            case let .settingsWindowKeyChanged(isKey):
                state.settingsWindowIsKey = isKey
                return .none

            case .windowAppeared:
                let was = state.isViewing
                state.windowCount += 1
                return .merge(.send(.menuBar(.windowCountChanged(state.windowCount))), viewing(was, state))

            case .windowDisappeared:
                let was = state.isViewing
                state.windowCount = max(0, state.windowCount - 1)
                if state.windowCount == 0 { state.windowHidden = false }
                return .merge(.send(.menuBar(.windowCountChanged(state.windowCount))), viewing(was, state))

            case let .windowVisibilityChanged(visible):
                let was = state.isViewing
                state.windowHidden = !visible
                return viewing(was, state)

            case .menuBar(.itemTapped):
                // "Stop default?" shows in the main window: bring it forward (the menu bar item may be all the person sees).
                if state.menuBar.stopQuestion != nil { state.openWindowRequests += 1 }
                return .none

            case .containers(.listLoaded(.success)):
                guard let pending = state.menuBarContainerTab, state.containers.container(pending.id) != nil else { return .none }
                state.menuBarContainerTab = nil
                return .send(.containers(.openTabTapped(pending.id, pending.tab)))

            case .menuBar(.quitDecided):
                // The quit question shows in the main window: bring it forward (the menu bar item may be all the person sees).
                if state.menuBar.quitQuestion { state.openWindowRequests += 1 }
                return .none

            case let .menuBar(.delegate(.help(id))):
                guard let item = HelpCommands.item(forCommand: id) else { return .none }
                return .send(.shell(.helpTapped(item)))

            case let .menuBar(.delegate(.useForDocker(machine))):
                // The shell switches docker, stores the person's choice and says so (T7: the menu never writes the target itself).
                return .send(.shell(.useForDockerTapped(machine)))

            case .menuBar(.delegate(.openWindow)):
                state.openWindowRequests += 1
                return .none

            // The menu bar stopped the machines (when asked) before it said terminate.
            case .menuBar(.delegate(.terminate)):
                return .send(.readyToTerminate)

            case .readyToTerminate:
                state.terminateRequested = true
                return .none

            case .openInNewWindow, .shell(.openInNewWindowTapped):
                guard let ref = ItemWindows.ref(state) else { return .none }
                state.itemWindowRequest = ref
                state.itemWindowRequests += 1
                return .none

            default:
                return .none
            }
        }
        .ifLet(\.$migrate, action: \.migrate) { MigrateFeature() }
    }

    /// The shell's Open in New Window button is on while the page on show has an item selected.
    static func syncItemWindow(_ state: inout State) {
        let available = ItemWindows.ref(state) != nil
        if state.shell.canOpenInNewWindow != available { state.shell.canOpenInNewWindow = available }
        // The status menu's Help submenu lists the Help menu's items (parity B1).
        let help = HelpItem.shown(project: state.shell.helpProject).map { MenuBarHelpItem(id: $0.commandID, title: $0.title) }
        if state.menuBar.helpItems != help { state.menuBar.helpItems = help }
    }

    /// Tells the live backend when the window starts or stops being seen.
    private func viewing(_ was: Bool, _ state: State) -> Effect<Action> {
        guard was != state.isViewing else { return .none }
        let liveViewer = liveViewer, now = state.isViewing
        return .run { _ in if now { await liveViewer.begin() } else { await liveViewer.end() } }
    }

    /// The value of `key` in a selection of the form `<path>?<key>=<value>` (percent-decoded), else nil.
    static func query(_ selection: String?, path: String, key: String) -> String? {
        guard let selection, selection.hasPrefix(path + "?") else { return nil }
        let items = URLComponents(string: "x:" + selection)?.queryItems ?? []
        guard let value = items.first(where: { $0.name == key })?.value, !value.isEmpty else { return nil }
        return value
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
            // "new?name=<n>": the sheet with a name (Customize… of first run and of the engine-off pages).
            if let name = Self.query(request.selection, path: "new", key: "name") {
                return .send(.machines(.newMachinePrefilled(name: name)))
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
            // "new" or "new?image=<ref>": the New Container sheet (an image's Run…).
            if request.selection == "new" { return .send(.containers(.newContainerTapped(image: nil))) }
            if let image = Self.query(request.selection, path: "new", key: "image") { return .send(.containers(.newContainerTapped(image: image))) }
            // "<id>?tab=logs" or "?tab=terminal": the menu bar's Logs and Terminal of a container.
            if let (id, name) = MenuContainerTab.parse(request.selection), let tab = DetailFeature.Tab(rawValue: name) {
                if state.containers.container(id) != nil, request.machine == nil || request.machine == state.containers.machine {
                    state.menuBarContainerTab = nil
                    return .send(.containers(.openTabTapped(id, tab)))
                }
                state.menuBarContainerTab = MenuBarContainerTab(id: id, tab: tab)
                return .none
            }
            if let id = request.selection { return .send(.containers(.selected(.container(id)))) }
            return .none
        default:
            return .none
        }
    }
}

/// A container tab the menu bar asked for, waiting for the Containers page to list the container.
struct MenuBarContainerTab: Equatable {
    var id: String
    var tab: DetailFeature.Tab
}
