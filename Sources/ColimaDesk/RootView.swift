import AppKit
import CastleDesign
import DeskBackend
import ComposableArchitecture
import DeskKit
import DeskTerminal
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
import SwiftUI

/// The main window: the first-run screen until it is done, then the shell with the page of the chosen sidebar row.
struct RootView: View {
    @Bindable var store: StoreOf<RootFeature>
    let options: LaunchOptions
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        // The palette comes from the scheme chosen below (`preferredColorScheme` is outside), so first run and the quit question follow Dark too.
        PaletteRoot {
            Group {
                if options.menuBarPanel {
                    MenuBarPanel(store: store.scope(state: \.menuBar, action: \.menuBar))
                        .frame(minWidth: 420, minHeight: 520)
                } else if store.showsFirstRun {
                    FirstRunView(store: store.scope(state: \.firstRun, action: \.firstRun))
                        .frame(minWidth: ShellWindow.minContentWidth, minHeight: ShellWindow.minContentHeight)
                } else {
                    ShellView(store: store.scope(state: \.shell, action: \.shell)) { item in page(item) }
                }
            }
            .confirmOverlay(isPresented: store.menuBar.quitQuestion && !options.menuBarPanel) {
                MenuBarQuitQuestion(store: store.scope(state: \.menuBar, action: \.menuBar))
            }
            .confirmOverlay(isPresented: store.menuBar.stopQuestion != nil && !options.menuBarPanel) {
                MenuBarStopQuestion(store: store.scope(state: \.menuBar, action: \.menuBar))
            }
        }
        .sheet(item: $store.scope(state: \.migrate, action: \.migrate)) { migrateStore in PaletteRoot { MigrateSheet(store: migrateStore) } }
        .preferredColorScheme(RootAppearance.colorScheme(options.appearance ?? store.appSettings?.appearance))
        .onAppear {
            store.send(.onAppear)
            store.send(.windowAppeared)
            if let size = options.windowSize { RootWindows.resizeMain(to: size) }
        }
        .onDisappear { store.send(.windowDisappeared) }
        // Hidden or in the Dock, the window shows nothing: the backend polls slowly until it shows again.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didHideNotification)) { _ in store.send(.windowVisibilityChanged(false)) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didUnhideNotification)) { _ in store.send(.windowVisibilityChanged(true)) }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didMiniaturizeNotification)) { note in
            if RootWindows.isMain(note.object) { store.send(.windowVisibilityChanged(false)) }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didDeminiaturizeNotification)) { note in
            if RootWindows.isMain(note.object) { store.send(.windowVisibilityChanged(true)) }
        }
        .onChange(of: store.openWindowRequests) { RootWindows.front(openWindow) }
        .onChange(of: store.settingsWindowRequests) { RootWindows.settings(openWindow) }
        .onChange(of: store.itemWindowRequests) {
            guard let ref = store.itemWindowRequest else { return }
            openWindow(id: "item", value: ref)
            NSApplication.shared.activate()   // the new window is the key one, so ⌘W closes it
        }
        .onChange(of: store.terminateRequested) { _, quit in if quit { NSApplication.shared.terminate(nil) } }
    }

    @ViewBuilder
    private func page(_ item: SidebarItem) -> some View {
        switch item.page {
        case .containers: ContainersView(store: store.scope(state: \.containers, action: \.containers))
        case .machines: MachinesView(store: store.scope(state: \.machines, action: \.machines))
        case .images: ImagesView(store: store.scope(state: \.images, action: \.images))
        case .volumes: VolumesView(store: store.scope(state: \.volumes, action: \.volumes))
        case .networks: NetworksView(store: store.scope(state: \.networks, action: \.networks))
        case .kubernetes: KubernetesView(store: store.scope(state: \.kubernetes, action: \.kubernetes))
        case .monitor: MonitorView(store: store.scope(state: \.monitor, action: \.monitor))
        case .commands: CommandsView(store: store.scope(state: \.commands, action: \.commands))
        case .about: AboutPageView(store: store.scope(state: \.about, action: \.about))
        case .settings: SettingsView(store: store.scope(state: \.settings, action: \.settings))
        }
    }
}

/// The menu bar item's label: the status icon. It stays alive while the app runs, so it also answers the menu's window and quit requests
/// when no window is open.
struct RootMenuBarLabel: View {
    @Bindable var store: StoreOf<RootFeature>
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        MenuBarLabel(store: store.scope(state: \.menuBar, action: \.menuBar))
            .onChange(of: store.openWindowRequests) { RootWindows.front(openWindow) }
            .onChange(of: store.settingsWindowRequests) { RootWindows.settings(openWindow) }
            .onChange(of: store.terminateRequested) { _, quit in if quit { NSApplication.shared.terminate(nil) } }
    }
}

enum RootAppearance {
    static func colorScheme(_ appearance: DeskSettings.Appearance?) -> ColorScheme? {
        switch appearance {
        case .light?: .light
        case .dark?: .dark
        case .system?, nil: nil
        }
    }
}

@MainActor
enum RootWindows {
    /// The height the hidden title bar adds to a window under its content.
    static let titleBarInset: CGFloat = 32
    /// Opens (or fronts) the Settings window and brings the app forward.
    static func settings(_ openWindow: OpenWindowAction) {
        openWindow(id: "settings")
        NSApplication.shared.activate()
    }

    /// The object of a window notification is the Settings window.
    static func isSettings(_ object: Any?) -> Bool {
        (object as? NSWindow)?.identifier?.rawValue.hasPrefix("settings") == true
    }

    /// The object of a window notification is the main window.
    static func isMain(_ object: Any?) -> Bool {
        (object as? NSWindow)?.identifier?.rawValue.hasPrefix("main") == true
    }

    /// Sets the main window's whole frame (title bar included) to `size`, keeping its top-left corner (`--window-size`).
    static func resizeMain(to size: CGSize) {
        DispatchQueue.main.async {
            guard let window = NSApplication.shared.windows.first(where: { $0.identifier?.rawValue.hasPrefix("main") == true }) else { return }
            let top = window.frame.maxY
            window.setFrame(NSRect(x: window.frame.minX, y: top - size.height, width: size.width, height: size.height), display: true)
        }
    }

    /// Fronts the main window when it exists, else opens it; then brings the app forward.
    static func front(_ openWindow: OpenWindowAction) {
        if let window = NSApplication.shared.windows.first(where: { $0.identifier?.rawValue.hasPrefix("main") == true }), window.isVisible {
            window.makeKeyAndOrderFront(nil)
        } else {
            openWindow(id: "main")
        }
        NSApplication.shared.activate()
    }
}

// MARK: - App

@main
struct ColimaDeskApp: App {
    static let options = LaunchOptions.parse(Array(CommandLine.arguments.dropFirst()))
    static let made = RootClients.make(options)
    static var clients: DeskClients { made.clients }

    @State private var store = Store(initialState: RootFeature.State(
        firstRunMode: ColimaDeskApp.options.firstRunMode,
        startDefaultRule: ColimaDeskApp.options.startDefaultRule(privateRun: RootClients.windowRestorationOff(ColimaDeskApp.options, environment: ProcessInfo.processInfo.environment))
    )) {
        RootFeature()
    } withDependencies: {
        ColimaDeskApp.clients.install(into: &$0)
        $0.liveViewer = ColimaDeskApp.made.liveViewer
        // Small UI memory (Containers folds) lives in the app's settings suite: a private run's own suite, never the standard domain.
        $0.defaultAppStorage = Backend.settingsDefaults(fake: ColimaDeskApp.options.backend == .fake)
        // The in-memory fake world writes no operations log into the person's Logs folder.
        if ColimaDeskApp.options.backend == .fake { $0.diagnosticsClient.appendLog = { _ in } }
        // Sparkle 2 (T10): a copy that cannot update (tests, a test id on the public feed, the placeholder key) answers "does not update itself".
        $0.updatesClient = AppUpdater.client
    }

    init() {
        // The updater starts after launch (its first scheduled check is Sparkle's own timer, never on the launch path).
        DispatchQueue.main.async { AppUpdater.shared.start() }
    }

    var body: some Scene {
        Window("Colima Desk", id: "main") {
            RootView(store: store, options: ColimaDeskApp.options)
                .environment(\.terminalExec, ColimaDeskApp.clients.exec)
        }
        .defaultSize(width: ColimaDeskApp.options.windowSize?.width ?? 1280, height: ColimaDeskApp.options.windowSize?.height ?? 800)
        .commands {
            ShellMenuCommands(store: store.scope(state: \.shell, action: \.shell))
            RootMenuCommands(store: store)
            TerminalMenuCommands()
        }
        // Settings is its own fixed-size window (D-033, contract `settings`), opened by the sidebar row, Command comma and the menu bar's Settings….
        Window("Settings", id: "settings") {
            PaletteRoot { SettingsWindowView(store: store.scope(state: \.settings, action: \.settings)) }
                // The hidden title bar still adds its 32 pt to the window under the content (a 672 tall window with an empty strip at the foot):
                // the window's layout is 608 and the 640 page overflows down into the 32 the title bar adds, so the whole window is 650 x 640.
                .frame(width: 650, height: 640)
                .frame(width: 650, height: 640 - RootWindows.titleBarInset, alignment: .top)
                .ignoresSafeArea(.container, edges: .top)
                .preferredColorScheme(RootAppearance.colorScheme(ColimaDeskApp.options.appearance ?? store.appSettings?.appearance))
                // Opened or fronted, the Settings window is the one the menus act for until the main window becomes key again (or it closes).
                .onAppear { store.send(.settingsWindowKeyChanged(true)) }
                .onDisappear { store.send(.settingsWindowKeyChanged(false)) }
                .onReceive(NotificationCenter.default.publisher(for: NSWindow.didBecomeKeyNotification)) { note in
                    if RootWindows.isSettings(note.object) { store.send(.settingsWindowKeyChanged(true)) }
                    if RootWindows.isMain(note.object) { store.send(.settingsWindowKeyChanged(false)) }
                }
        }
        .windowStyle(.hiddenTitleBar)       // 650 x 640 for the whole window; the pane name is drawn over the content column
        .windowResizability(.contentSize)
        .defaultPosition(.center)
        // Open in New Window (parity C11): one window per item (opening it again fronts it), ⌘W closes it.
        WindowGroup("Item", id: "item", for: ItemWindowRef.self) { $ref in
            if let ref {
                ItemWindowView(ref: ref, appearance: ColimaDeskApp.options.appearance ?? store.appSettings?.appearance, clients: ColimaDeskApp.clients)
                    .environment(\.terminalExec, ColimaDeskApp.clients.exec)
                    .onAppear { store.send(.windowAppeared) }
                    .onDisappear { store.send(.windowDisappeared) }
            }
        }
        .defaultSize(width: 760, height: 620)
        MenuBarExtra(isInserted: Binding(get: { store.appSettings?.showMenuBarIcon ?? true }, set: { _ in })) {
            MenuBarContent(store: store.scope(state: \.menuBar, action: \.menuBar))
                .onAppear { store.send(.menuBar(.onAppear)) }
        } label: {
            RootMenuBarLabel(store: store)
        }
    }
}

