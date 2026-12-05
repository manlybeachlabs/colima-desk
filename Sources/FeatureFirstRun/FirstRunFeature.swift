import ComposableArchitecture
import DeskKit
import Foundation

/// First run: Colima must be installed, a machine must exist and the Docker context must point at Colima.
/// The screen shows the first step that is not done; every step has one button.
@Reducer
public struct FirstRunFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Load: Equatable, Sendable {
            case loading
            case loaded
            case failed(DeskError)
        }

        public enum Step: Equatable, Sendable, CaseIterable {
            case colima, machine, docker
        }

        public var load: Load = .loading
        public var settings = DeskSettings()
        public var colimaPath: String?
        public var machines: [String] = []
        public var contexts: [DeskContext] = []
        public var isChecking = false
        public var toast: String?
        /// The person finished first run (the shell then shows the app).
        public var isFinished = false

        public init() {}

        public func isDone(_ step: Step) -> Bool {
            switch step {
            case .colima: colimaPath != nil || settings.colimaPath != nil
            case .machine: !machines.isEmpty
            case .docker: contexts.first(where: \.isCurrent).flatMap { DockerContextNaming.machine(of: $0.name) } != nil
            }
        }

        /// The first step not done; nil when all are.
        public var currentStep: Step? { Step.allCases.first { !isDone($0) } }

        /// The machine whose Docker context the switch uses: the default machine, else the first.
        public var contextMachine: String? {
            if let name = settings.defaultMachine, machines.contains(name) { return name }
            return machines.first
        }
    }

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
        case checkAgain
        case loaded(Snapshot)
        case loadFailed(DeskError)
        case createDefaultMachine
        case switchToColima
        case contextsLoaded([DeskContext], ContextSwitch)
        case switchFailed(DeskError)
        case finish
        case finishFailed(DeskError)
        case toastCleared
    }

    private enum CancelID { case toast }

    @Dependency(\.settingsClient) var settingsClient
    @Dependency(\.systemClient) var systemClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock

    public init() {}

    /// The Machines page opens the new machine sheet when it is asked for this selection.
    public static let newMachineSelection = "new"

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.load == .loading else { return .none }
                return load()
            case .checkAgain:
                state.isChecking = true
                return load()
            case let .loaded(snapshot):
                state.load = .loaded
                state.isChecking = false
                state.settings = snapshot.settings
                state.colimaPath = snapshot.colimaPath
                state.machines = snapshot.machines
                state.contexts = snapshot.contexts
                return .none
            case let .loadFailed(error):
                state.load = .failed(error)
                state.isChecking = false
                return .none
            case .createDefaultMachine:
                return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: Self.newMachineSelection)) }
            case .switchToColima:
                guard let machine = state.contextMachine else { return .none }
                let name = DockerContextNaming.contextName(of: machine)
                return .run { send in
                    do {
                        let result = try await contextClient.useMachineContext(name)
                        await send(.contextsLoaded(try await contextClient.dockerContexts(), result))
                    } catch { await send(.switchFailed(.wrap(error))) }
                }
            case let .contextsLoaded(contexts, result):
                state.contexts = contexts
                return showToast(&state, result.sentence)
            case let .switchFailed(error):
                return showToast(&state, "Could not switch the Docker context: \(error.message)")
            case .finish:
                var settings = state.settings
                settings.firstRunDone = true
                state.settings = settings
                state.isFinished = true
                return .run { [settings] send in
                    do { try await settingsClient.save(settings) } catch { await send(.finishFailed(.wrap(error))) }
                }
            case let .finishFailed(error):
                state.isFinished = false
                state.settings.firstRunDone = false
                return showToast(&state, "Could not save: \(error.message)")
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
                let path = (try? await systemClient.colimaPath()) ?? nil
                let machines = (try? await machinesClient.list().map(\.name)) ?? []
                let contexts = (try? await contextClient.dockerContexts()) ?? []
                await send(.loaded(Snapshot(settings: settings, colimaPath: path, machines: machines, contexts: contexts)))
            } catch {
                await send(.loadFailed(.wrap(error)))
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

