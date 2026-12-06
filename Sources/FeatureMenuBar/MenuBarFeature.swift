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
        /// The Help submenu (OrbStack's status menu Help ▸, parity B1): (command id, title) of the app's Help menu, set by the app root.
        public var helpItems: [MenuBarHelpItem] = []
        public var machines: [Machine] = []
        /// Machines with a start or stop in flight from this menu.
        public var busy: Set<String> = []
        /// The sentence of the last failed start or stop, by machine.
        public var problems: [String: String] = [:]
        /// The quit question is showing.
        public var quitQuestion = false
        public var stopOnQuit = false
        /// "Also stop the machines" is running: the question stays open with a progress line.
        public var quitStopping = false
        /// The sentence of the stop that failed or ran out of time; the question then offers Quit Anyway.
        public var quitError: String?
        public var windowCount = 0
        /// The last state seen of each backend operation (a change reloads the machines).
        var operationStates: [UUID: DeskOperation.State] = [:]
        /// The backend operations last seen (a create shows as "work · Creating… 1:12" and turns the icon to changing).
        public var operations: [DeskOperation] = []
        /// Where docker commands in Terminal go (the shell reads it; the menu's Context switch writes it too).
        @Shared(.dockerTarget) public var dockerTarget: DockerTarget?

        public init(phase: Phase = .idle, machines: [Machine] = [], busy: Set<String> = [], problems: [String: String] = [:], quitQuestion: Bool = false, windowCount: Int = 0) {
            self.phase = phase; self.machines = machines; self.busy = busy; self.problems = problems; self.quitQuestion = quitQuestion; self.windowCount = windowCount
        }

        public static let rowLimit = 8

        public var iconState: IconState {
            if case .failed(let error) = phase, error.code != .colimaNotInstalled { return .error }
            if !problems.isEmpty || machines.contains(where: { $0.status == .error }) { return .error }
            if !busy.isEmpty || machines.contains(where: { $0.status.isBusy }) || runningCreate != nil { return .changing }
            if machines.contains(where: { $0.status == .running }) { return .running }
            return .stopped
        }
        public var visibleMachines: ArraySlice<Machine> { machines.prefix(Self.rowLimit) }

        /// The header line: "Colima running", "Colima stopped", "Colima not installed" (M40: never "stopped" when it is missing).
        public var header: String {
            notInstalled ? "Colima not installed" : iconState.accessibilityText
        }

        /// A create that runs now (M20): its machine may not be listed yet.
        public var runningCreate: DeskOperation? { operations.last { $0.kind == .create && !$0.state.isFinished } }

        /// docker commands go to this machine: its row carries `>_`.
        public func isDockerTarget(_ name: String) -> Bool { dockerTarget?.uses(name) ?? false }

        /// The items of the Context submenu: the running machines (docker's current one checked), and "Another Docker app" when docker
        /// commands go elsewhere than Colima.
        public var contextItems: [ContextItem] {
            var items = machines.filter { $0.status == .running }.map { ContextItem(id: $0.name, title: $0.name, checked: isDockerTarget($0.name), machine: $0.name) }
            if let target = dockerTarget, target.contextName != nil, !target.isColima {
                items.append(ContextItem(id: "other", title: "Another Docker app", checked: true, machine: nil))
            }
            return items
        }
        public var hiddenCount: Int { max(0, machines.count - Self.rowLimit) }
        public var anyRunning: Bool { machines.contains { $0.status == .running } }
        /// A machine is starting or stopping (from here, from the window or from outside): quitting would cut it half way.
        public var changingNames: [String] { machines.filter { $0.status.isBusy || busy.contains($0.name) }.map(\.name) }
        /// Quit asks when a machine runs or changes state.
        public var quitNeedsQuestion: Bool { anyRunning || !changingNames.isEmpty }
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
        case quitDecided(TaskResult<[Machine]>)
        case quitConfirmed
        case quitStopFinished(failure: String?)
        case quitAnywayTapped
        case pollTick
        case quitCancelled
        case windowCountChanged(Int)
        /// Context ▸ <machine>: docker commands in Terminal go to that machine.
        case contextPicked(String)
        case contextSwitched(machine: String, Result<ContextSwitch, DeskError>)
        case dockerTargetRead(DockerTarget?)
        /// "Create Default Machine…" when there is no machine: the recommended machine, then the window shows its progress.
        case createDefaultTapped
        case createDefaultFinished(DeskError?)
        /// An item of the Help submenu (the root runs it as the Help menu's item).
        case helpTapped(String)
        case delegate(Delegate)
    }

    public enum Delegate: Equatable, Sendable {
        /// The app root runs the Help menu item with this command id.
        case help(String)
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
    @Dependency(\.continuousClock) var clock
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.hostClient) var host

    /// How long "Also stop the machines" waits before it says so (the operation limit is much longer).
    public static let quitStopLimit: Duration = .seconds(60)
    /// How often the menu reads the machines while the app runs (a machine can change outside the app).
    public static let pollInterval: Duration = .seconds(10)

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                // Opening the menu on a failure keeps the failure shown while it reads again (Refresh shows the loading line).
                if case .failed = state.phase { return load(&state, keepShown: true) }
                return load(&state)
            case .startListening:
                return .merge(
                    .run { [operationsClient] send in
                        for await operations in operationsClient.updates() { await send(.operationsChanged(operations)) }
                    }
                    .cancellable(id: CancelID.listener, cancelInFlight: true),
                    // A machine changed outside the app (cdesk, a terminal, a crash) shows in the icon and decides the quit question.
                    .run { [clock] send in
                        for await _ in clock.timer(interval: Self.pollInterval) { await send(.pollTick) }
                    }
                    .cancellable(id: CancelID.poll, cancelInFlight: true)
                )
            case .pollTick:
                guard state.busy.isEmpty, !state.quitStopping else { return .none }
                return load(&state)
            case let .operationsChanged(operations):
                state.operations = operations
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
            case let .contextPicked(machine):
                guard !state.isDockerTarget(machine) else { return .none }
                return .run { [contextClient] send in
                    do { await send(.contextSwitched(machine: machine, .success(try await contextClient.useMachineContext(DockerContextNaming.contextName(of: machine))))) }
                    catch { await send(.contextSwitched(machine: machine, .failure(DeskError.wrap(error)))) }
                }
            case let .contextSwitched(machine, .success):
                state.problems[machine] = nil
                state.$dockerTarget.withLock { $0 = DockerTarget(contextName: DockerContextNaming.contextName(of: machine)) }
                return .none
            case let .contextSwitched(machine, .failure(error)):
                state.problems[machine] = "Couldn't make docker commands use \(machine). \(error.message)"
                return .run { [contextClient] send in await send(.dockerTargetRead(await Self.readTarget(contextClient))) }
            case let .dockerTargetRead(target):
                if let target, target != state.dockerTarget { state.$dockerTarget.withLock { $0 = target } }
                return .none
            case .createDefaultTapped:
                guard state.machines.isEmpty, state.runningCreate == nil else { return .none }
                return .merge(
                    .send(.delegate(.openWindow)),
                    .run { [machines, host] send in
                        do { try await createDefaultMachine(machines: machines, host: host); await send(.createDefaultFinished(nil)) }
                        catch { await send(.createDefaultFinished(DeskError.wrap(error))) }
                    }
                )
            case .createDefaultFinished:
                // The window and the Machines page show the result (and a failure with its step); read the machines again.
                return load(&state)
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
            case let .helpTapped(id):
                return .send(.delegate(.help(id)))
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
                // Read the machines first: one may have changed outside the app since the menu last looked.
                guard !state.quitQuestion else { return .none }
                return .run { [machines] send in await send(.quitDecided(TaskResult { try await machines.list() })) }
            case let .quitDecided(result):
                if case let .success(list) = result { state.machines = list; state.phase = .loaded }
                guard state.quitNeedsQuestion else { return .send(.delegate(.terminate(stopMachines: false))) }
                state.quitQuestion = true
                state.quitError = nil
                return .none
            case let .quitStopToggled(on):
                state.stopOnQuit = on
                return .none
            case .quitConfirmed:
                guard state.stopOnQuit else {
                    state.quitQuestion = false
                    return .send(.delegate(.terminate(stopMachines: false)))
                }
                guard !state.quitStopping else { return .none }
                state.quitStopping = true
                state.quitError = nil
                let names = state.machines.filter { $0.status == .running || $0.status == .starting }.map(\.name)
                return .run { [machines, clock] send in
                    await send(.quitStopFinished(failure: await Self.stopAll(names, machines: machines, clock: clock)))
                }
                .cancellable(id: CancelID.quitStop, cancelInFlight: true)
            case let .quitStopFinished(failure):
                state.quitStopping = false
                if let failure {
                    state.quitError = failure
                    return .none
                }
                state.quitQuestion = false
                return .send(.delegate(.terminate(stopMachines: false)))
            case .quitAnywayTapped:
                state.quitQuestion = false
                state.quitStopping = false
                state.quitError = nil
                return .send(.delegate(.terminate(stopMachines: false)))
            case .quitCancelled:
                state.quitQuestion = false
                state.stopOnQuit = false
                state.quitStopping = false
                state.quitError = nil
                return .cancel(id: CancelID.quitStop)
            case let .windowCountChanged(count):
                state.windowCount = count
                let policy = state.dockPolicy
                return .run { [activation] _ in await activation.apply(policy) }
            case .delegate:
                return .none
            }
        }
    }

    private enum CancelID { case listener, load, poll, quitStop }

    /// Stops the machines together; the first failure (or the time limit) is the sentence returned, nil when all stopped.
    static func stopAll(_ names: [String], machines: MachinesClient, clock: any Clock<Duration>) async -> String? {
        guard !names.isEmpty else { return nil }
        return await withTaskGroup(of: String?.self) { group in
            group.addTask {
                let failures = await withTaskGroup(of: String?.self) { stops in
                    for name in names {
                        stops.addTask {
                            do { try await machines.stop(name); return nil }
                            catch { return "Could not stop \(name): \((error as? DeskError ?? .wrap(error)).message)" }
                        }
                    }
                    return await stops.compactMap { $0 }.reduce(into: [String]()) { $0.append($1) }
                }
                return failures.first
            }
            group.addTask {
                try? await clock.sleep(for: Self.quitStopLimit)
                return Task.isCancelled ? nil : "Stopping took longer than a minute"
            }
            // The first finished task answers; a stop that finished clean beats the timer, a timer that fired ends the wait.
            var answer: String??
            for await result in group {
                if answer == nil { answer = .some(result) }
                group.cancelAll()
            }
            return answer ?? nil
        }
    }

    /// Reads the machines (and where docker commands go); the rows already on show stay until the answer comes.
    private func load(_ state: inout State, keepShown: Bool = false) -> Effect<Action> {
        if state.phase != .loaded, !keepShown { state.phase = .loading }
        return .run { [machines, contextClient] send in
            async let target = Self.readTarget(contextClient)
            let list = await TaskResult { try await machines.list() }
            if let read = await target { await send(.dockerTargetRead(read)) }
            await send(.loaded(list))
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    /// The current Docker context as a target; nil when it cannot be read.
    static func readTarget(_ contextClient: ContextClient) async -> DockerTarget? {
        guard let contexts = try? await contextClient.dockerContexts(), let current = contexts.first(where: \.isCurrent) else { return nil }
        return DockerTarget(contextName: current.name)
    }
}

/// An item of the status menu's Help submenu.
public struct MenuBarHelpItem: Equatable, Identifiable, Sendable {
    public var id: String
    public var title: String
    public init(id: String, title: String) { self.id = id; self.title = title }
}
