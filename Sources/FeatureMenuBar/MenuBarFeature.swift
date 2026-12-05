import ComposableArchitecture
import DeskKit
import Foundation

/// The menu bar launcher: status icon, one row per machine with Start or Stop, Open Colima Desk, Settings…, Quit.
@Reducer
public struct MenuBarFeature: Sendable {
    public enum Phase: Equatable, Sendable {
        case idle, loading, loaded, failed(DeskError)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var phase: Phase = .idle
        public var machines: [Machine] = []
        /// Machines with a start or stop in flight from this menu.
        public var busy: Set<String> = []
        /// The sentence of the last failed start or stop, by machine.
        public var problems: [String: String] = [:]
        /// The quit question is showing.
        public var quitQuestion = false
        public var stopOnQuit = false
        public var windowCount = 0
        /// The last state seen of each backend operation (a change reloads the machines).
        var operationStates: [UUID: DeskOperation.State] = [:]

        public init(phase: Phase = .idle, machines: [Machine] = [], busy: Set<String> = [], problems: [String: String] = [:], quitQuestion: Bool = false, windowCount: Int = 0) {
            self.phase = phase; self.machines = machines; self.busy = busy; self.problems = problems; self.quitQuestion = quitQuestion; self.windowCount = windowCount
        }

        public static let rowLimit = 8

        public var iconState: IconState {
            if case .failed(let error) = phase, error.code != .colimaNotInstalled { return .error }
            if !problems.isEmpty || machines.contains(where: { $0.status == .error }) { return .error }
            if !busy.isEmpty || machines.contains(where: { $0.status.isBusy }) { return .changing }
            if machines.contains(where: { $0.status == .running }) { return .running }
            return .stopped
        }
        public var visibleMachines: ArraySlice<Machine> { machines.prefix(Self.rowLimit) }
        public var hiddenCount: Int { max(0, machines.count - Self.rowLimit) }
        public var anyRunning: Bool { machines.contains { $0.status == .running } }
        public var notInstalled: Bool { if case .failed(let e) = phase { e.code == .colimaNotInstalled } else { false } }
        public var dockPolicy: DockPolicy { .forWindowCount(windowCount) }
        public func item(for machine: Machine) -> RowItem { busy.contains(machine.name) ? .none : .of(machine.status) }
    }

    public enum Action: Equatable, Sendable {
        /// The menu opened: read the machines again (the rows stay while it loads).
        case onAppear
        /// The app root starts this once: every change of a backend operation (a start or stop in the window) reloads the machines.
        case startListening
        case operationsChanged([DeskOperation])
        case refreshTapped
        case loaded(TaskResult<[Machine]>)
        case itemTapped(String)
        case itemFinished(String, TaskResult<[Machine]>)
        case moreTapped
        case openTapped
        case settingsTapped
        case quitTapped
        case quitStopToggled(Bool)
        case quitConfirmed
        case quitCancelled
        case windowCountChanged(Int)
        case delegate(Delegate)
    }

    public enum Delegate: Equatable, Sendable {
        /// The app root opens (or fronts) the main window.
        case openWindow
        /// The app root ends the app; `stopMachines` is the answer to the quit question.
        case terminate(stopMachines: Bool)
    }

    public init() {}

    @Dependency(\.machinesClient) var machines
    @Dependency(\.navigator) var navigator
    @Dependency(\.operationsClient) var operationsClient
    @Dependency(\.activationPolicy) var activation

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                return load(&state)
            case .startListening:
                return .run { [operationsClient] send in
                    for await operations in operationsClient.updates() { await send(.operationsChanged(operations)) }
                }
                .cancellable(id: CancelID.listener, cancelInFlight: true)
            case let .operationsChanged(operations):
                let states = Dictionary(operations.map { ($0.id, $0.state) }, uniquingKeysWith: { _, last in last })
                guard states != state.operationStates else { return .none }
                state.operationStates = states
                // A start or stop from this menu reloads when it finishes: skip while one is in flight.
                guard state.busy.isEmpty else { return .none }
                return load(&state)
            case .refreshTapped:
                return load(&state)
            case let .loaded(.success(list)):
                state.machines = list
                state.phase = .loaded
                return .none
            case let .loaded(.failure(error)):
                state.phase = .failed(error as? DeskError ?? .wrap(error))
                return .none
            case let .itemTapped(name):
                guard let machine = state.machines.first(where: { $0.name == name }), state.item(for: machine) != .none else { return .none }
                let starting = state.item(for: machine) == .start
                state.busy.insert(name)
                state.problems[name] = nil
                if let i = state.machines.firstIndex(where: { $0.name == name }) { state.machines[i].status = starting ? .starting : .stopping }
                return .run { [machines] send in
                    await send(.itemFinished(name, TaskResult {
                        if starting { try await machines.start(name) } else { try await machines.stop(name) }
                        return try await machines.list()
                    }))
                }
            case let .itemFinished(name, .success(list)):
                state.busy.remove(name)
                state.machines = list
                return .none
            case let .itemFinished(name, .failure(error)):
                state.busy.remove(name)
                state.problems[name] = (error as? DeskError ?? .wrap(error)).message
                // The machine keeps its state: read it again.
                return .run { [machines] send in await send(.loaded(TaskResult { try await machines.list() })) }
            case .moreTapped:
                return .run { [navigator] send in
                    navigator.open(NavigationRequest(page: .machines))
                    await send(.delegate(.openWindow))
                }
            case .openTapped:
                return .send(.delegate(.openWindow))
            case .settingsTapped:
                return .run { [navigator] send in
                    navigator.open(NavigationRequest(page: .settings))
                    await send(.delegate(.openWindow))
                }
            case .quitTapped:
                guard state.anyRunning else { return .send(.delegate(.terminate(stopMachines: false))) }
                state.quitQuestion = true
                return .none
            case let .quitStopToggled(on):
                state.stopOnQuit = on
                return .none
            case .quitConfirmed:
                state.quitQuestion = false
                return .send(.delegate(.terminate(stopMachines: state.stopOnQuit)))
            case .quitCancelled:
                state.quitQuestion = false
                state.stopOnQuit = false
                return .none
            case let .windowCountChanged(count):
                state.windowCount = count
                let policy = state.dockPolicy
                return .run { [activation] _ in await activation.apply(policy) }
            case .delegate:
                return .none
            }
        }
    }

    private enum CancelID { case listener, load }

    /// Reads the machines; the rows already on show stay until the answer comes.
    private func load(_ state: inout State) -> Effect<Action> {
        if state.phase != .loaded { state.phase = .loading }
        return .run { [machines] send in await send(.loaded(TaskResult { try await machines.list() })) }
            .cancellable(id: CancelID.load, cancelInFlight: true)
    }
}
