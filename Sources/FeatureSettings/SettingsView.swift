import AppKit
import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Settings window: a title row, the pane tabs, and the pane under them (General, Colima, Docker).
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
            CastleTabBar(SettingsFeature.State.Pane.allCases.map { .init($0.title, symbol: $0.symbol, id: "settings-show-\($0.rawValue)") },
                         selection: SettingsFeature.State.Pane.allCases.firstIndex(of: store.pane) ?? 0) { index in
                store.send(.selectPane(SettingsFeature.State.Pane.allCases[index]))
            }
            .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.m)
            .accessibilityElement(children: .contain).accessibilityIdentifier("settings-tabs")
            CastleScroll { pane }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var pane: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch store.pane {
            case .general: SettingsGeneralPane(store: store)
            case .colima: SettingsColimaPane(store: store)
            case .docker: SettingsDockerPane(store: store)
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xl)
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-pane-\(store.pane.rawValue)")
    }
}

// MARK: General

struct SettingsGeneralPane: View {
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            FormGroup("Startup") {
                ToggleRow("Launch Colima Desk at login", isOn: Binding(get: { store.settings.launchAtLogin }, set: { store.send(.setLaunchAtLogin($0)) }),
                          help: "Starts Colima Desk when you log in", divider: false, id: "settings-launch-at-login")
                ToggleRow("Start the default machine when Colima Desk opens",
                          isOn: Binding(get: { store.settings.startDefaultMachineOnOpen }, set: { store.send(.setStartDefaultMachine($0)) }),
                          help: "docker commands work as soon as the app opens. Turn off to start it yourself.", id: "settings-start-default")
            }
            // settings-S25: what Quit does when machines run; the quit question's "Don't ask again" saves here too.
            FormGroup("Quitting") {
                FormControlRow(SettingsFeature.quitMachinesTitle, help: "What Quit does when machines run. Ask every time shows the question.", divider: false) {
                    quitMachinesPicker
                }
            }
            FormGroup("Look") {
                ChoiceRow("Appearance", options: ["System", "Light", "Dark"],
                          selection: Binding(get: { DeskSettings.Appearance.allCases.firstIndex(of: store.settings.appearance) ?? 0 },
                                             set: { store.send(.setAppearance(DeskSettings.Appearance.allCases[$0])) }),
                          divider: false, id: "settings-appearance",
                          segmentIDs: DeskSettings.Appearance.allCases.map { "settings-appearance-\($0.rawValue)" })
                ToggleRow("Show the menu bar icon", isOn: Binding(get: { store.settings.showMenuBarIcon }, set: { store.send(.setMenuBarIcon($0)) }),
                          help: "Machines and containers one click away", id: "settings-menu-bar-icon")
            }
            SettingsUpdatesGroup(store: store)
        }
    }

    /// A popup like "Machine shown when the app opens": Ask every time, Stop the machines, Keep them running.
    private var quitMachinesPicker: some View {
        let chosen = SettingsFeature.quitMachinesWords(store.settings.quitWithMachinesRunning)
        return Menu {
            ForEach(DeskSettings.QuitMachines.allCases, id: \.self) { choice in
                Button(SettingsFeature.quitMachinesWords(choice)) { store.send(.setQuitWithMachines(choice)) }
                    .accessibilityIdentifier("settings-quit-machines-\(choice.rawValue)")
            }
        } label: {
            Text(chosen).font(.castle(.body)).lineLimit(1).frame(maxWidth: 220, alignment: .trailing)
        }
        .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).fixedSize()
        .accessibilityLabel(SettingsFeature.quitMachinesTitle).accessibilityValue(chosen)
        .accessibilityIdentifier("settings-quit-machines")
    }
}

/// General > Updates (T10): Sparkle's own two switches, the version and the last check, and Check for Updates….
/// A copy that cannot update (a test or development build) shows why, with the switches off and dimmed.
struct SettingsUpdatesGroup: View {
    @Environment(\.isStaticRender) private var isStatic
    let store: StoreOf<SettingsFeature>

    var body: some View {
        let updates = store.updates
        FormGroup("Updates") {
            ToggleRow(UpdatesWords.automaticChecks, isOn: Binding(get: { updates.automaticChecks }, set: { store.send(.setAutomaticChecks($0)) }),
                      help: UpdatesWords.automaticChecksHelp, divider: false, id: "settings-updates-auto-check")
                .disabled(!updates.canUpdate)
            ToggleRow(UpdatesWords.automaticDownloads, isOn: Binding(get: { updates.automaticDownloads }, set: { store.send(.setAutomaticDownloads($0)) }),
                      help: UpdatesWords.automaticDownloadsHelp, id: "settings-updates-auto-download")
                .disabled(!updates.canUpdate || !updates.automaticChecks)
            FormControlRow(versionTerm, help: updates.canUpdate ? "Last checked: \(UpdatesWords.lastChecked(updates.lastCheck))" : updates.reason) {
                Button(UpdatesWords.checkForUpdates) { store.send(.checkForUpdatesTapped) }
                    .buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                    .accessibilityIdentifier("settings-updates-check")
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("settings-updates-version")
        }
        // A snapshot render draws the fixed state and asks no updater.
        .onAppear { if !isStatic { store.send(.updatesAppeared) } }
    }

    private var versionTerm: String { store.appVersion.isEmpty ? "Colima Desk" : "Colima Desk \(store.appVersion)" }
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
                            CopyButton("Copy", symbol: "doc.on.doc", id: "settings-install-copy") { store.send(.copyInstallCommand); return true }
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
                FormControlRow("Machine shown when the app opens", help: "Docker and Kubernetes pages show it first", divider: false) {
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
        let dockers = SettingsFeature.dockersChoice
        return Menu {
            Button(dockers) { store.send(.setDefaultMachine(nil)) }.accessibilityIdentifier("settings-default-machine-first")
            ForEach(names, id: \.self) { name in
                Button(name) { store.send(.setDefaultMachine(name)) }.accessibilityIdentifier("settings-default-machine-\(name)")
            }
        } label: {
            Text(chosen ?? dockers).font(.castle(.body)).lineLimit(1).truncationMode(.middle).frame(maxWidth: 220, alignment: .trailing)
        }
        .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).fixedSize()
        .accessibilityLabel("Machine shown when the app opens").accessibilityValue(chosen ?? dockers)
        .accessibilityIdentifier("settings-default-machine")
    }
}

// MARK: Docker

struct SettingsDockerPane: View {
    @Environment(\.palette) private var p
    let store: StoreOf<SettingsFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            Text("docker commands in Terminal go to one place at a time.").font(.castle(.body)).foregroundStyle(p.text2)
                .accessibilityIdentifier("settings-docker-header")
            if store.state.colimaContexts.isEmpty && !store.state.dockerNotColima {
                QuietNote("Nothing to choose yet. Start a machine and Colima adds it here.").accessibilityIdentifier("settings-docker-empty")
            } else {
                FormGroup("docker commands go to") {
                    if store.state.dockerNotColima {
                        // A context that is not Colima's: one read-only row, never its name (owner's rule).
                        FormControlRow("Not Colima", help: "docker commands in Terminal don't use Colima. Use a machine below.", divider: false) {
                            Badge("In use", tone: .gray).accessibilityIdentifier("settings-docker-current")
                        }
                        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-docker-row-not-colima")
                    }
                    ForEach(Array(store.state.colimaContexts.enumerated()), id: \.element.id) { index, context in
                        contextRow(context, divider: index > 0 || store.state.dockerNotColima)
                    }
                }
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-docker-list")
    }

    private func contextRow(_ context: DeskContext, divider: Bool) -> some View {
        // The machine's name first, its socket second (M23); a context Colima did not make says what it is.
        return FormControlRow(SettingsFeature.contextTitle(context.name), help: context.endpoint, divider: divider) {
            if context.isCurrent {
                Badge("In use", tone: .green).accessibilityIdentifier("settings-docker-current")
            } else {
                Button("Use") { store.send(.useDockerContext(context.name)) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                    .accessibilityLabel("Use \(SettingsFeature.contextTitle(context.name))").accessibilityIdentifier("settings-docker-use-\(context.name)")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("settings-docker-row-\(context.name)")
    }
}

// MARK: AppKit helpers (view only; never run in a render)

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
