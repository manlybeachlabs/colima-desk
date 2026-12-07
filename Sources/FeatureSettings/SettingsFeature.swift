import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Settings window: panes General, Colima and Docker (one About: the About page has the version and Licences, EV2-11). Every change is saved at once through `SettingsClient`;
/// a failed save puts the old value back and says why in a toast.
@Reducer
public struct SettingsFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Pane: String, CaseIterable, Equatable, Sendable {
            case general, colima, docker
            public var title: String {
                switch self {
                case .general: "General"
                case .colima: "Colima"
                case .docker: "Docker"
                }
            }
            public var symbol: String {
                switch self {
                case .general: "gearshape"
                case .colima: "shippingbox"
                case .docker: "externaldrive.connected.to.line.below"
                }
            }
        }

        public enum Load: Equatable, Sendable {
            case loading
            case loaded
            case failed(DeskError)
        }

        public var pane: Pane = .general
        public var load: Load = .loading
        public var settings = DeskSettings()
        /// Where Colima was found (nil: not found).
        public var detectedColimaPath: String?
        public var isCheckingColima = false
        public var machines: [String] = []
        public var contexts: [DeskContext] = []
        /// The Docker pane's rows: Colima machines only (owner's rule: Colima Desk shows only Colima's state).
        public var colimaContexts: [DeskContext] { contexts.filter { DockerContextNaming.machine(of: $0.name) != nil } }
        /// docker commands go to a context that is not a Colima machine: the pane says "Not Colima", read only.
        public var dockerNotColima: Bool { contexts.contains { $0.isCurrent && DockerContextNaming.machine(of: $0.name) == nil } }
        public var toast: String?
        public var release: String
        public var build: String
        /// General > Updates: what the updater says (Sparkle 2 in the app; a test or preview copy cannot update).
        public var updates: UpdatesStatus = .unavailable
        /// The running version and build ("0.2.1 (642)"), for the Updates group.
        public var appVersion = ""

        public init(pane: Pane = .general, release: String = "0.1.0", build: String = "1") {
            self.pane = pane
            self.release = release
            self.build = build
        }

        /// The path in use: the person's choice, else the detected one.
        public var effectiveColimaPath: String? { settings.colimaPath ?? detectedColimaPath }
        public var colimaFound: Bool { effectiveColimaPath != nil }
    }

    /// What one load brings back.
    public struct Snapshot: Equatable, Sendable {
        public var settings: DeskSettings
        public var colimaPath: String?
        public var machines: [String]
        public var contexts: [DeskContext]
        public init(settings: DeskSettings, colimaPath: String?, machines: [String], contexts: [DeskContext]) {
            self.settings = settings; self.colimaPath = colimaPath; self.machines = machines; self.contexts = contexts
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case reload
        case loaded(Snapshot)
        case loadFailed(DeskError)
        case selectPane(State.Pane)

        // General
        case setLaunchAtLogin(Bool)
        case launchAtLoginFailed(DeskError)
        case setAppearance(DeskSettings.Appearance)
        case setMenuBarIcon(Bool)
        // General > Updates (Sparkle's own settings, kept by Sparkle)
        case updatesAppeared
        case updatesLoaded(UpdatesStatus, version: String)
        case checkForUpdatesTapped
        case setAutomaticChecks(Bool)
        case setAutomaticDownloads(Bool)
        // Colima
        case setColimaPath(String)
        case resetColimaPath
        case checkColimaAgain
        case copyInstallCommand
        case colimaChecked(String?)
        case setDefaultMachine(String?)
        /// "Start the default machine when Colima Desk opens" (T12).
        case setStartDefaultMachine(Bool)
        /// General > Quitting (settings-S25): what Quit does when machines run.
        case setQuitWithMachines(DeskSettings.QuitMachines)
        case setRefreshSeconds(Double)
        // Docker
        case useDockerContext(String)
        case dockerContextsLoaded([DeskContext], ContextSwitch)
        case dockerSwitchFailed(DeskError)

        case saved
        case saveFailed(DeskError, previous: DeskSettings)
        case toastCleared
    }

    private enum CancelID { case toast }

    public static let installCommand = "brew install colima"
    public static let refreshRange: ClosedRange<Double> = 1...60

    /// The Settings choice that follows docker (nil: the machine docker commands use).
    public static let dockersChoice = "The one docker uses (recommended)"
    /// General > Quitting (settings-S25).
    public static let quitMachinesTitle = "When quitting with machines running"
    public static func quitMachinesWords(_ choice: DeskSettings.QuitMachines) -> String {
        switch choice {
        case .ask: "Ask every time"
        case .stop: "Stop the machines"
        case .keepRunning: "Keep them running"
        }
    }

    /// A Docker pane row's title: the machine's name for a Colima context, else "Not Colima" (Colima Desk never names another app).
    public static func contextTitle(_ context: String) -> String {
        if let machine = DockerContextNaming.machine(of: context) { return machine }
        return "Not Colima"
    }

    @Dependency(\.settingsClient) var settingsClient
    @Dependency(\.systemClient) var systemClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.updatesClient) var updatesClient
    @Dependency(\.diagnosticsClient) var diagnostics
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                // Every time the page shows: the machines and Docker contexts may have changed elsewhere. Values on show stay meanwhile.
                return load()
            case .reload:
                state.load = .loading
                return load()
            case let .loaded(snapshot):
                state.load = .loaded
                state.settings = snapshot.settings
                state.detectedColimaPath = snapshot.colimaPath
                state.machines = snapshot.machines
                state.contexts = snapshot.contexts
                return .none
            case let .loadFailed(error):
                state.load = .failed(error)
                return .none
            case let .selectPane(pane):
                state.pane = pane
                return .none

            case let .setLaunchAtLogin(on):
                guard state.settings.launchAtLogin != on else { return .none }
                state.settings.launchAtLogin = on
                let saved = state.settings
                // The system first; the choice is saved only after it worked, so the next launch does not undo it.
                return .run { send in
                    do { try await settingsClient.setLaunchAtLogin(on) } catch { await send(.launchAtLoginFailed(.wrap(error))); return }
                    do { try await settingsClient.save(saved); await send(.saved) } catch {
                        var previous = saved
                        previous.launchAtLogin = !on
                        await send(.saveFailed(.wrap(error), previous: previous))
                    }
                }
            case let .launchAtLoginFailed(error):
                state.settings.launchAtLogin.toggle()
                return showToast(&state, "Could not change launch at login: \(error.message)")
            case let .setAppearance(appearance):
                return change(&state) { $0.appearance = appearance }
            case let .setMenuBarIcon(on):
                return change(&state) { $0.showMenuBarIcon = on }

            case .updatesAppeared:
                return loadUpdates()
            case let .updatesLoaded(status, version):
                state.updates = status
                state.appVersion = version
                return .none
            case .checkForUpdatesTapped:
                // Sparkle's window answers (up to date, the update and its notes, or the error); the last check time follows.
                return .run { send in
                    await updatesClient.checkForUpdates()
                    await send(.updatesAppeared)
                }
            case let .setAutomaticChecks(on):
                guard state.updates.canUpdate, state.updates.automaticChecks != on else { return .none }
                state.updates.automaticChecks = on
                return .run { send in
                    await updatesClient.setAutomaticChecks(on)
                    await send(.updatesAppeared)
                }
            case let .setAutomaticDownloads(on):
                guard state.updates.canUpdate, state.updates.automaticDownloads != on else { return .none }
                state.updates.automaticDownloads = on
                return .run { send in
                    await updatesClient.setAutomaticDownloads(on)
                    await send(.updatesAppeared)
                }

            case let .setColimaPath(path):
                let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
                return change(&state) { $0.colimaPath = trimmed.isEmpty ? nil : trimmed }
            case .resetColimaPath:
                guard state.settings.colimaPath != nil else { return .none }
                return .merge(change(&state) { $0.colimaPath = nil }, checkColima(&state))
            case .checkColimaAgain:
                return checkColima(&state)
            case .copyInstallCommand:
                return .run { _ in await hostClient.copy(SettingsFeature.installCommand) }
            case let .colimaChecked(path):
                state.isCheckingColima = false
                state.detectedColimaPath = path
                return .none
            case let .setDefaultMachine(name):
                return change(&state) { $0.defaultMachine = name }
            case let .setStartDefaultMachine(on):
                return change(&state) { $0.startDefaultMachineOnOpen = on }
            case let .setQuitWithMachines(choice):
                return change(&state) { $0.quitWithMachinesRunning = choice }
            case let .setRefreshSeconds(seconds):
                let clamped = min(max(seconds.rounded(), Self.refreshRange.lowerBound), Self.refreshRange.upperBound)
                return change(&state) { $0.refreshSeconds = clamped }

            case let .useDockerContext(name):
                guard state.contexts.contains(where: { $0.name == name && !$0.isCurrent }) else { return .none }
                return .run { send in
                    do {
                        let result = try await contextClient.useMachineContext(name)
                        await send(.dockerContextsLoaded(try await contextClient.dockerContexts(), result))
                    } catch { await send(.dockerSwitchFailed(.wrap(error))) }
                }
            case let .dockerContextsLoaded(contexts, result):
                state.contexts = contexts
                return showToast(&state, result.sentence)
            case let .dockerSwitchFailed(error):
                return showToast(&state, "Could not switch the Docker context: \(error.message)")

            case .saved:
                return .none
            case let .saveFailed(error, previous):
                state.settings = previous
                return showToast(&state, "Could not save the setting: \(error.message)")
            case .toastCleared:
                state.toast = nil
                return .none
            }
        }
    }

    private func load() -> Effect<Action> {
        .run { send in
            do {
                let settings = try await settingsClient.load()
                let path = try? await systemClient.colimaPath()
                let machines = (try? await machinesClient.list().map(\.name)) ?? []
                let contexts = (try? await contextClient.dockerContexts()) ?? []
                await send(.loaded(Snapshot(settings: settings, colimaPath: path ?? nil, machines: machines, contexts: contexts)))
            } catch {
                await send(.loadFailed(.wrap(error)))
            }
        }
    }

    private func loadUpdates() -> Effect<Action> {
        .run { send in
            let status = await updatesClient.status()
            await send(.updatesLoaded(status, version: diagnostics.appVersion()))
        }
    }

    private func checkColima(_ state: inout State) -> Effect<Action> {
        state.isCheckingColima = true
        return .run { send in
            await send(.colimaChecked((try? await systemClient.colimaPath()) ?? nil))
        }
    }

    /// Applies `edit` to the settings at once and saves; a failed save puts the old settings back.
    private func change(_ state: inout State, _ edit: (inout DeskSettings) -> Void) -> Effect<Action> {
        let previous = state.settings
        var changed = previous
        edit(&changed)
        let new = changed
        guard new != previous else { return .none }
        state.settings = new
        return .run { send in
            do {
                try await settingsClient.save(new)
                await send(.saved)
            } catch {
                await send(.saveFailed(.wrap(error), previous: previous))
            }
        }
    }

    private func showToast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastCleared)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
