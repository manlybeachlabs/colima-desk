// The app root: launch options, the choice of fake or live clients, and the composition of every feature.
// After phase 0 only the coordinator edits this file (the merge switches it from fake to live).
//
//   ColimaDesk --backend fake --scenario busy-20     (development: the in-memory fake world)
//   ColimaDesk --backend live                        (the backend on the real or fake `colima`)
import CastleDesign
import ComposableArchitecture
import DeskBackend
import DeskFakes
import DeskKit
import DeskTerminal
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
import SwiftUI

// MARK: - Launch options

struct LaunchOptions: Equatable, Sendable {
    enum BackendKind: String, Sendable { case fake, live }

    var backend: BackendKind = .fake
    var scenario: Scenario = .busy20
    /// Lifecycle step delay of the fake world in milliseconds (`--fake-delay 0` for fast UI runs).
    var fakeDelayMilliseconds = 400

    /// Reads `--backend fake|live`, `--scenario <name>` and `--fake-delay <ms>`; unknown arguments (the ones macOS adds) are ignored.
    static func parse(_ arguments: [String]) -> LaunchOptions {
        var options = LaunchOptions()
        var index = arguments.startIndex
        while index < arguments.endIndex {
            let argument = arguments[index]
            let next = arguments.index(after: index) < arguments.endIndex ? arguments[arguments.index(after: index)] : nil
            switch argument {
            case "--backend":
                if let value = next.flatMap(BackendKind.init(rawValue:)) { options.backend = value } else { warn("--backend takes fake or live") }
                index += 1
            case "--scenario":
                if let value = next.flatMap(Scenario.init(rawValue:)) { options.scenario = value } else {
                    warn("--scenario takes one of: \(Scenario.allCases.map(\.rawValue).joined(separator: ", "))")
                }
                index += 1
            case "--fake-delay":
                if let value = next.flatMap(Int.init) { options.fakeDelayMilliseconds = max(0, value) }
                index += 1
            default:
                break
            }
            index += 1
        }
        return options
    }

    private static func warn(_ text: String) {
        FileHandle.standardError.write(Data("ColimaDesk: \(text)\n".utf8))
    }
}

// MARK: - Clients

enum RootClients {
    /// Every client for the chosen backend.
    static func make(_ options: LaunchOptions) -> DeskClients {
        switch options.backend {
        case .fake:
            let world = World(scenario: options.scenario, delay: .milliseconds(options.fakeDelayMilliseconds))
            world.installAsPreview()
            return world.clients
        case .live:
            return Backend().clients
        }
    }
}

// MARK: - Root feature

/// Composes every page feature. The shell job (SHL-T1) builds the real window layout in FeatureShell; until then this root shows a plain sidebar.
@Reducer
struct RootFeature {
    @ObservableState
    struct State: Equatable {
        var page: Page = .containers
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
    }

    enum Action {
        case onAppear
        case select(Page)
        case navigate(NavigationRequest)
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

    @Dependency(\.navigator) var navigator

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
                return .run { send in
                    for await request in navigator.requests() { await send(.navigate(request)) }
                }
            case let .select(page):
                state.page = page
                return .none
            case let .navigate(request):
                state.page = request.page
                return .none
            default:
                return .none
            }
        }
    }
}

/// Every menu command the features declare (the shell turns them into menus).
enum RootCommands {
    static let all: [DeskMenuCommand] = ShellCommands.commands + ContainersCommands.commands + MachinesCommands.commands + ImagesCommands.commands
        + VolumesCommands.commands + NetworksCommands.commands + KubernetesCommands.commands + MonitorCommands.commands + CommandsCommands.commands
        + SettingsCommands.commands + FirstRunCommands.commands + MenuBarCommands.commands
}

struct RootView: View {
    @Bindable var store: StoreOf<RootFeature>

    var body: some View {
        NavigationSplitView {
            List(Page.allCases, id: \.self) { page in
                Button(page.rawValue.capitalized) { store.send(.select(page)) }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("sidebar-\(page.rawValue)")
            }
            .navigationSplitViewColumnWidth(min: 180, ideal: 200)
        } detail: {
            page(store.page)
        }
        .onAppear { store.send(.onAppear) }
    }

    @ViewBuilder
    private func page(_ page: Page) -> some View {
        switch page {
        case .containers: ContainersView(store: store.scope(state: \.containers, action: \.containers))
        case .machines: MachinesView(store: store.scope(state: \.machines, action: \.machines))
        case .images: ImagesView(store: store.scope(state: \.images, action: \.images))
        case .volumes: VolumesView(store: store.scope(state: \.volumes, action: \.volumes))
        case .networks: NetworksView(store: store.scope(state: \.networks, action: \.networks))
        case .kubernetes: KubernetesView(store: store.scope(state: \.kubernetes, action: \.kubernetes))
        case .monitor: MonitorView(store: store.scope(state: \.monitor, action: \.monitor))
        case .commands: CommandsView(store: store.scope(state: \.commands, action: \.commands))
        case .settings: SettingsView(store: store.scope(state: \.settings, action: \.settings))
        }
    }
}

// MARK: - App

@main
struct ColimaDeskApp: App {
    static let options = LaunchOptions.parse(Array(CommandLine.arguments.dropFirst()))
    static let clients = RootClients.make(options)

    @State private var store = Store(initialState: RootFeature.State()) {
        RootFeature()
    } withDependencies: {
        ColimaDeskApp.clients.install(into: &$0)
    }

    var body: some Scene {
        WindowGroup("Colima Desk", id: "main") {
            RootView(store: store)
                .frame(minWidth: 900, minHeight: 560)
        }
        MenuBarExtra("Colima Desk", systemImage: "shippingbox") {
            MenuBarView(store: store.scope(state: \.menuBar, action: \.menuBar))
        }
        Settings {
            SettingsView(store: store.scope(state: \.settings, action: \.settings))
        }
    }
}
