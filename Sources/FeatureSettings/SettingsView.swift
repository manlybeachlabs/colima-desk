import AppKit
import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Settings window: a title row, the pane tabs, and the pane under them (General, Colima, Docker, About).
public struct SettingsView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<SettingsFeature>

    public init(store: StoreOf<SettingsFeature>) {
        self.store = store
    }

    public var body: some View {
        Group {
            switch store.load {
            case .loading:
                VStack(spacing: CastleSpace.m) {
                    IndeterminateMeter().frame(width: 160)
                    Text("Loading settings…").font(.castle(.body)).foregroundStyle(p.text2)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("settings-loading")
            case let .failed(error):
                ErrorScreen(title: "Settings could not be loaded", sentence: error.message, details: error.recovery, id: "settings-error") { store.send(.reload) }
            case .loaded:
                loaded
            }
        }
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-settings")
        .onAppear { store.send(.onAppear) }
        .preferredColorScheme(scheme)
        .sheet(isPresented: Binding(get: { store.showsLicences }, set: { store.send(.showLicences($0)) })) {
            PaletteRoot {
                LicensesSheetView(store.licences, toggle: { store.send(.toggleLicence($0)) }, close: { store.send(.showLicences(false)) })
            }
        }
        .toast(store.toast)
    }

    private var scheme: ColorScheme? {
        switch store.settings.appearance {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }

    private var loaded: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow("Settings", subtitle: store.pane.title)
            CastleTabBar(SettingsFeature.State.Pane.allCases.map { .init($0.title, symbol: $0.symbol) },
                         selection: SettingsFeature.State.Pane.allCases.firstIndex(of: store.pane) ?? 0) { index in
                store.send(.selectPane(SettingsFeature.State.Pane.allCases[index]))
            }
            .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.m)
            .accessibilityIdentifier("settings-tabs")
            CastleScroll { pane }
            paneShortcuts
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var pane: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch store.pane {
            case .general: SettingsGeneralPane(store: store)
            case .colima: SettingsColimaPane(store: store)
            case .docker: SettingsDockerPane(store: store)
            case .about: SettingsAboutPane(store: store)
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xl)
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-pane-\(store.pane.rawValue)")
    }

    /// Command-1 to Command-4 switch the pane; the buttons draw nothing.
    private var paneShortcuts: some View {
        HStack {
            ForEach(Array(SettingsFeature.State.Pane.allCases.enumerated()), id: \.element) { index, pane in
                Button(pane.title) { store.send(.selectPane(pane)) }
                    .keyboardShortcut(KeyEquivalent(Character("\(index + 1)")), modifiers: .command)
                    .accessibilityLabel("Show \(pane.title) pane")
                    .accessibilityIdentifier("settings-show-\(pane.rawValue)")
            }
        }
        // DS-REQUEST: CastleTabBar with an id per tab; until then these invisible buttons give the shortcuts and the ids to press.
        .opacity(0).frame(width: 1, height: 1).allowsHitTesting(false)
    }
}

// MARK: General

struct SettingsGeneralPane: View {
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            FormGroup("Startup") {
                ToggleRow("Launch Colima Desk at login", isOn: Binding(get: { store.settings.launchAtLogin }, set: { store.send(.setLaunchAtLogin($0)) }),
                          help: "Opens the app in the menu bar when you log in", divider: false, id: "settings-launch-at-login")
            }
            FormGroup("Look") {
                ChoiceRow("Appearance", options: ["System", "Light", "Dark"],
                          selection: Binding(get: { DeskSettings.Appearance.allCases.firstIndex(of: store.settings.appearance) ?? 0 },
                                             set: { store.send(.setAppearance(DeskSettings.Appearance.allCases[$0])) }),
                          divider: false, id: "settings-appearance")
                ToggleRow("Show the menu bar icon", isOn: Binding(get: { store.settings.showMenuBarIcon }, set: { store.send(.setMenuBarIcon($0)) }),
                          help: "Machines and containers one click away", id: "settings-menu-bar-icon")
            }
        }
    }
}

// MARK: Colima

struct SettingsColimaPane: View {
    @Environment(\.palette) private var p
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            if !store.colimaFound {
                NoticeBox(tint: .orange) {
                    VStack(alignment: .leading, spacing: CastleSpace.s) {
                        Text("Colima was not found").font(.castle(.body, .semibold)).foregroundStyle(p.text)
                        Text("Install it with Homebrew, or choose where it is below.").font(.castle(.body)).foregroundStyle(p.text2)
                        HStack(spacing: CastleSpace.s) {
                            Text("brew install colima").font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                                .accessibilityIdentifier("settings-install-command")
                            CopyButton("Copy", symbol: "doc.on.doc", id: "settings-install-copy") { SettingsPasteboard.copy("brew install colima") }
                            Button("Check Again") { store.send(.checkColimaAgain) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                                .accessibilityIdentifier("settings-check-again")
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .accessibilityIdentifier("settings-colima-missing")
            }
            FormGroup("Colima") {
                PathPickerRow("Colima program", path: store.effectiveColimaPath ?? "",
                              placeholder: "Not found",
                              help: store.settings.colimaPath == nil ? (store.detectedColimaPath == nil ? "Looked on the PATH and in Homebrew's folders" : "Found automatically") : "Chosen by you",
                              divider: false, id: "settings-colima-path") {
                    if let path = SettingsOpenPanel.chooseExecutable() { store.send(.setColimaPath(path)) }
                }
                if store.settings.colimaPath != nil {
                    FormControlRow("Use the detected program", help: store.detectedColimaPath.map { "Detected: \($0)" } ?? "Nothing was detected") {
                        Button("Use Detected Path") { store.send(.resetColimaPath) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                            .accessibilityIdentifier("settings-colima-path-reset")
                    }
                }
            }
            FormGroup("Machines") {
                FormControlRow("Default machine", help: "The machine the app opens on", divider: false) {
                    defaultMachinePicker
                }
                SliderRow("Refresh every", value: Binding(get: { store.settings.refreshSeconds }, set: { store.send(.setRefreshSeconds($0)) }),
                          in: SettingsFeature.refreshRange, step: 1, help: "How often machine state is checked", id: "settings-refresh") { "\(Int($0)) s" }
            }
        }
    }

    private var defaultMachinePicker: some View {
        let names = store.machines
        let chosen = store.settings.defaultMachine
        return Menu {
            Button("First running one") { store.send(.setDefaultMachine(nil)) }.accessibilityIdentifier("settings-default-machine-first")
            ForEach(names, id: \.self) { name in
                Button(name) { store.send(.setDefaultMachine(name)) }.accessibilityIdentifier("settings-default-machine-\(name)")
            }
        } label: {
            Text(chosen ?? "First running one").font(.castle(.body)).lineLimit(1).truncationMode(.middle).frame(maxWidth: 200, alignment: .trailing)
        }
        .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).fixedSize()
        .accessibilityLabel("Default machine").accessibilityValue(chosen ?? "First running one")
        .accessibilityIdentifier("settings-default-machine")
    }
}

// MARK: Docker

struct SettingsDockerPane: View {
    @Environment(\.palette) private var p
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            if store.contexts.isEmpty {
                QuietNote("There are no Docker contexts yet. Start a machine and Colima adds its own.").accessibilityIdentifier("settings-docker-empty")
            } else {
                FormGroup("Docker context") {
                    ForEach(Array(store.contexts.enumerated()), id: \.element.id) { index, context in
                        contextRow(context, divider: index > 0)
                    }
                }
                QuietNote("The Docker context is the machine your docker command talks to.")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-docker-list")
    }

    private func contextRow(_ context: DeskContext, divider: Bool) -> some View {
        let machine = DockerContextNaming.machine(of: context.name)
        return FormControlRow(context.name, help: [machine.map { "Machine \($0)" }, context.endpoint].compactMap { $0 }.joined(separator: " · "), divider: divider) {
            if context.isCurrent {
                Badge("In use", tone: .green).accessibilityIdentifier("settings-docker-current")
            } else {
                Button("Use") { store.send(.useDockerContext(context.name)) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                    .accessibilityLabel("Use Docker context \(context.name)").accessibilityIdentifier("settings-docker-use-\(context.name)")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-docker-row-\(context.name)")
    }
}

// MARK: About

struct SettingsAboutPane: View {
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            AboutView(AboutModel(release: store.release, build: store.build),
                      actions: {
                          var actions = AboutActions()
                          actions.licences = { store.send(.showLicences(true)) }
                          return actions
                      }())
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
                .frame(maxWidth: .infinity)
                .accessibilityIdentifier("settings-about")
        }
    }
}

// MARK: AppKit helpers (view only; never run in a render)

enum SettingsPasteboard {
    @MainActor static func copy(_ text: String) -> Bool {
        let pb = NSPasteboard.general
        pb.clearContents()
        return pb.setString(text, forType: .string)
    }
}

enum SettingsOpenPanel {
    // CONTRACT-REQUEST: a FilePickerClient would let a reducer ask for a file; until then the view asks AppKit and sends the path as an action.
    @MainActor static func chooseExecutable() -> String? {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = "Choose the colima program"
        return panel.runModal() == .OK ? panel.url?.path : nil
    }
}
