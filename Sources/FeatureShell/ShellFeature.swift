import ComposableArchitecture
import DeskKit
import Foundation

/// The main window around every page: the sidebar selection, the hide-sidebar toggle, the machine picker (the shared `SelectedMachine`),
/// the sidebar badges, the navigation requests of the other pages, the menu shortcuts and the toast.
/// The pages themselves are composed by the app root, which passes their views to `ShellView` (FeatureShell cannot see the other features).
@Reducer
public struct ShellFeature: Sendable {
    /// What the picker knows about the machines.
    public enum MachinesLoad: Equatable, Sendable {
        case loading
        case loaded
        case failed(DeskError)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        /// The sidebar row on show.
        public var selection: SidebarItem
        public var sidebarVisible: Bool
        public var machines: [Machine]
        public var load: MachinesLoad
        /// The machine every Docker and Kubernetes page shows.
        @Shared(.selectedMachine) public var selectedMachine: String?
        /// The picked machine's engine state, for every page (the shell is its only writer).
        @Shared(.engineState) public var engineState: EngineState
        /// The backend operations last seen (running and recently finished), for the engine state.
        var operations: [DeskOperation] = []
        /// Containers of the chosen machine whose health check fails.
        public var unhealthyContainers: Int
        /// Pods of the chosen machine that are not running and ready.
        public var podsNotRunning: Int
        /// The one-line toast at the foot of the window.
        public var toast: String?
        /// The machine picker's list is open.
        public var pickerPresented: Bool
        /// The last state seen of each backend operation (a change reloads the machines).
        var operationStates: [UUID: DeskOperation.State]
        /// The saved Settings choice of the machine the app opens on (nil: `default`).
        public var defaultMachine: String?
        /// How often the machines are read again, in seconds (the saved Settings choice; 0: not at all).
        public var refreshSeconds: Double

        public init(selection: SidebarItem = .containers, sidebarVisible: Bool = true, machines: [Machine] = [], load: MachinesLoad = .loading,
                    unhealthyContainers: Int = 0, podsNotRunning: Int = 0, toast: String? = nil, pickerPresented: Bool = false) {
            self.selection = selection
            self.sidebarVisible = sidebarVisible
            self.machines = machines
            self.load = load
            self.unhealthyContainers = unhealthyContainers
            self.podsNotRunning = podsNotRunning
            self.toast = toast
            self.pickerPresented = pickerPresented
            self.operationStates = [:]
            self.defaultMachine = nil
            self.refreshSeconds = 0
        }

        /// The page on show.
        public var page: Page { selection.page }

        /// The chosen machine, when it is in the list.
        public var currentMachine: Machine? { machines.first { $0.name == selectedMachine } }

        /// The count on a sidebar row (0: no badge).
        public func badge(_ item: SidebarItem) -> Int {
            switch item {
            case .containers: unhealthyContainers
            case .pods: podsNotRunning
            case .machines: machines.filter { $0.status == .error }.count
            default: 0
            }
        }

        /// What the picker's label says.
        public var pickerTitle: String {
            switch load {
            case .loading: currentMachine?.name ?? selectedMachine ?? "Loading…"
            case let .failed(error): error.code == .colimaNotInstalled ? "Colima not installed" : "Machines unavailable"
            case .loaded: currentMachine?.name ?? "No machine"
            }
        }

        /// The machine the rules pick: the one chosen before while it exists, else the saved default machine while it exists, else `default`,
        /// else the first running one, else the first.
        public static func pick(_ machines: [Machine], keeping current: String?, defaultMachine: String? = nil) -> String? {
            if let current, machines.contains(where: { $0.name == current }) { return current }
            if let defaultMachine, machines.contains(where: { $0.name == defaultMachine }) { return defaultMachine }
            if machines.contains(where: { $0.name == "default" }) { return "default" }
            return (machines.first { $0.status == .running } ?? machines.first)?.name
        }
    }

    public enum Action: Equatable, Sendable {
        /// The shell's page appeared: load the machines.
        case onAppear
        /// The app root starts this once, while the app runs (the first-run screen and the menu bar's requests need it too): listen to
        /// navigation requests and operations.
        case startListening
        /// The Settings choices the shell applies (the root sends them once read and after each change).
        case settingsApplied(defaultMachine: String?, refreshSeconds: Double)
        /// The refresh timer fired: read the machines again.
        case refreshTick
        case machinesLoaded(Result<[Machine], DeskError>)
        case badgesLoaded(unhealthyContainers: Int, podsNotRunning: Int)
        case sidebarSelected(SidebarItem)
        /// The split view folded or opened the sidebar (its own gesture or the system toggle).
        case sidebarVisibilityChanged(Bool)
        case hideSidebarTapped
        case showSidebarTapped
        case pickerTapped
        /// The picker's list opened or closed (a click outside, Esc).
        case pickerPresentationChanged(Bool)
        case machinePicked(String)
        case manageMachinesTapped
        case newMachineTapped
        case retryTapped
        /// A menu command by id (`ShellCommands`): `shell-go-<item>`, `shell-toggle-sidebar`.
        case menuCommand(String)
        case navigated(NavigationRequest)
        case operationsChanged([DeskOperation])
        /// Shows a toast (the root and the pages may send it).
        case showToast(String)
        case toastExpired
    }

    enum CancelID { case listeners, load, badges, toast, refresh }

    /// How long a toast stays.
    public static let toastDuration: Duration = .seconds(3)

    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.kubeClient) var kubeClient
    @Dependency(\.operationsClient) var operationsClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.load = .loading
                return loadMachines()

            case .startListening:
                let navigator = navigator, operationsClient = operationsClient
                return .run { send in
                    await withTaskGroup(of: Void.self) { group in
                        group.addTask { for await request in navigator.requests() { await send(.navigated(request)) } }
                        group.addTask { for await operations in operationsClient.updates() { await send(.operationsChanged(operations)) } }
                    }
                }
                .cancellable(id: CancelID.listeners, cancelInFlight: true)

            case let .settingsApplied(defaultMachine, refreshSeconds):
                let intervalChanged = refreshSeconds != state.refreshSeconds
                state.defaultMachine = defaultMachine
                state.refreshSeconds = refreshSeconds
                guard intervalChanged else { return .none }
                guard refreshSeconds > 0 else { return .cancel(id: CancelID.refresh) }
                let clock = clock
                return .run { send in
                    for await _ in clock.timer(interval: .seconds(refreshSeconds)) { await send(.refreshTick) }
                }
                .cancellable(id: CancelID.refresh, cancelInFlight: true)

            case .refreshTick:
                return loadMachines()

            case let .machinesLoaded(.success(machines)):
                state.machines = machines
                state.load = .loaded
                let picked = State.pick(machines, keeping: state.selectedMachine, defaultMachine: state.defaultMachine)
                if picked != state.selectedMachine { state.$selectedMachine.withLock { $0 = picked } }
                updateEngineState(&state)
                return loadBadges(state)

            case let .machinesLoaded(.failure(error)):
                state.machines = []
                state.load = .failed(error)
                state.unhealthyContainers = 0
                state.podsNotRunning = 0
                updateEngineState(&state)
                return .cancel(id: CancelID.badges)

            case let .badgesLoaded(unhealthy, pods):
                state.unhealthyContainers = unhealthy
                state.podsNotRunning = pods
                return .none

            case let .sidebarSelected(item):
                state.selection = item
                return .none

            case let .sidebarVisibilityChanged(visible):
                state.sidebarVisible = visible
                return .none

            case .hideSidebarTapped:
                state.sidebarVisible = false
                return .none

            case .showSidebarTapped:
                state.sidebarVisible = true
                return .none

            case .pickerTapped:
                state.pickerPresented.toggle()
                return .none

            case let .pickerPresentationChanged(presented):
                state.pickerPresented = presented
                return .none

            case let .machinePicked(name):
                state.pickerPresented = false
                guard name != state.selectedMachine, state.machines.contains(where: { $0.name == name }) else { return .none }
                state.$selectedMachine.withLock { $0 = name }
                state.unhealthyContainers = 0
                state.podsNotRunning = 0
                updateEngineState(&state)
                return .merge(loadBadges(state), show(&state, "Showing \(name)"))

            case .manageMachinesTapped, .newMachineTapped:
                state.pickerPresented = false
                state.selection = .machines
                return .none

            case .retryTapped:
                state.load = .loading
                return loadMachines()

            case let .menuCommand(id):
                if id == ShellCommands.toggleSidebar {
                    state.sidebarVisible.toggle()
                } else if let item = ShellCommands.item(forCommand: id) {
                    state.selection = item
                }
                return .none

            case let .navigated(request):
                state.selection = SidebarItem.item(for: request)
                guard let machine = request.machine, machine != state.selectedMachine else { return .none }
                state.$selectedMachine.withLock { $0 = machine }
                state.unhealthyContainers = 0
                state.podsNotRunning = 0
                updateEngineState(&state)
                return loadBadges(state)

            case let .operationsChanged(operations):
                state.operations = operations
                updateEngineState(&state)
                let states = Dictionary(operations.map { ($0.id, $0.state) }, uniquingKeysWith: { _, last in last })
                guard states != state.operationStates else { return .none }
                state.operationStates = states
                return loadMachines()

            case let .showToast(text):
                return show(&state, text)

            case .toastExpired:
                state.toast = nil
                return .none
            }
        }
    }

    /// The baseline engine-state producer: from the machines read, the picked machine and the operations (A2 refines it with start on open).
    /// Stays `.unknown` until the first read answers. Reads the clock only when an operation or a starting machine needs the time so far.
    private func updateEngineState(_ state: inout State) {
        let machines: [Machine]?, error: DeskError?
        switch state.load {
        case .loading:
            // Before the first answer (or during a retry) keep what is known: no flash of "no machine".
            guard !state.machines.isEmpty else { return }
            (machines, error) = (state.machines, nil)
        case .loaded: (machines, error) = (state.machines, nil)
        case let .failed(e): (machines, error) = (nil, e)
        }
        let needsTime = state.operations.contains { !$0.state.isFinished || $0.state == .failed }
            || state.machines.contains { $0.status == .starting }
        let now = needsTime ? date.now : Date(timeIntervalSince1970: 0)
        let engine = EngineState.derive(machines: machines, loadError: error, selected: state.selectedMachine, operations: state.operations, now: now)
        if engine != state.engineState { state.$engineState.withLock { $0 = engine } }
    }

    private func loadMachines() -> Effect<Action> {
        let machinesClient = machinesClient
        return .run { send in
            do { await send(.machinesLoaded(.success(try await machinesClient.list()))) }
            catch { await send(.machinesLoaded(.failure(DeskError.wrap(error)))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    /// Counts the unhealthy containers and the pods that need a look on the chosen machine (a running one only; a failed call counts 0).
    private func loadBadges(_ state: State) -> Effect<Action> {
        guard let machine = state.currentMachine, machine.status == .running else {
            return .merge(.cancel(id: CancelID.badges), .send(.badgesLoaded(unhealthyContainers: 0, podsNotRunning: 0)))
        }
        let containersClient = containersClient, kubeClient = kubeClient
        return .run { send in
            let containers = (try? await containersClient.list(machine.name)) ?? []
            let pods = machine.kubernetes ? ((try? await kubeClient.pods(machine.name, nil)) ?? []) : []
            await send(.badgesLoaded(unhealthyContainers: containers.filter { $0.health == .unhealthy }.count,
                                     podsNotRunning: pods.filter(Self.needsLook).count))
        }
        .cancellable(id: CancelID.badges, cancelInFlight: true)
    }

    /// A pod that is not running and ready (and has not finished).
    static func needsLook(_ pod: Pod) -> Bool {
        switch pod.phase {
        case "Succeeded", "Completed": false
        case "Running": pod.ready < pod.total
        default: true
        }
    }

    private func show(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        let clock = clock
        return .run { send in
            try await clock.sleep(for: Self.toastDuration)
            await send(.toastExpired)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
