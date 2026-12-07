import ComposableArchitecture
import DeskKit
import Foundation

/// The menu bar launcher (docs/spec-menubar.md): the status icon and its menu: Open Colima Desk, the running containers of the running
/// machines (a submenu per Compose project and per lone container), the Kubernetes line, a submenu per machine, Help, Settings…, Quit.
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
        /// "Don't ask again" (menubar-S36): Quit saves the answer as the setting "When quitting with machines running".
        public var rememberQuit = false
        /// "Also stop the machines" is running: the question stays open with a progress line.
        public var quitStopping = false
        /// The sentence of the stop that failed or ran out of time; the question then offers Quit Anyway.
        public var quitError: String?
        public var windowCount = 0
        /// The last state seen of each backend operation (a change reloads the machines).
        var operationStates: [UUID: DeskOperation.State] = [:]
        /// The backend operations last seen (a create shows as "work · Creating… 1:12" and turns the icon to changing).
        public var operations: [DeskOperation] = []
        /// The last known running containers of each running machine (read when the menu opens; kept while a new read runs).
        public var containers: [String: [Container]] = [:]
        /// The running pods of each running machine with Kubernetes on.
        public var pods: [String: Int] = [:]
        /// Machines whose containers are being read now: the menu shows the last known list with "Updating…".
        public var reading: Set<String> = []
        /// The sentence of a failed container read, by machine (the last known list stays).
        public var readProblems: [String: String] = [:]
        /// Containers (ids) and projects ("<machine>/<project>") with a restart or stop in flight from the menu.
        public var containerBusy: Set<String> = []
        /// The sentence of the last failed container or project action.
        public var containerProblem: String?
        /// "Stop default?": the machine whose Stop waits for the person's answer (it has running containers).
        public var stopQuestion: String?
        /// The next machine read also reads the containers (an open of the menu, an action from it).
        var containersWanted = false
        /// Where docker commands in Terminal go (the shell reads it; the menu's "Use for docker commands" writes it too).
        @Shared(.dockerTarget) public var dockerTarget: DockerTarget?
        /// The person's choice for docker commands (T7). The shell is the only writer of both keys: the menu only reads them.
        @Shared(.dockerChoice) public var dockerChoice: String?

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

        /// The header line: "default running · 3 containers", "2 machines running · 14 containers", "No machine running",
        /// "Colima not installed" (M40: never "stopped" when it is missing).
        public var header: String {
            if notInstalled { return "Colima not installed" }
            if case .failed = phase { return IconState.error.accessibilityText }
            if phase != .loaded { return "Colima" }
            let running = machines.filter { $0.status == .running }
            if running.isEmpty {
                if let changing = machines.first(where: { $0.status.isBusy }) { return "\(shortened(changing.name)) \(stateWord(changing.status).lowercased())" }
                return machines.isEmpty ? "No machines yet" : "No machine running"
            }
            let lead = running.count == 1 ? "\(shortened(running[0].name)) running" : "\(running.count) machines running"
            let known = running.compactMap { containers[$0.name] }
            guard known.count == running.count else { return lead }
            return lead + " · " + containersWord(known.joined().filter(MenuContainersSection.listed).count)
        }

        /// The Containers section built from the last known lists.
        public var containersSection: MenuContainersSection { MenuContainersSection.build(machines: machines, containers: containers) }
        /// A read runs: the section shows "Updating…" under its header.
        public var updating: Bool { !reading.isEmpty }

        /// The Kubernetes lines: one per running machine with Kubernetes on whose pods were read.
        public var kubernetesLines: [(machine: String, title: String)] {
            let on = machines.filter { $0.status == .running && $0.kubernetes }.filter { pods[$0.name] != nil }
            return on.map { ($0.name, kubernetesTitle(machine: on.count > 1 ? $0.name : nil, running: pods[$0.name] ?? 0)) }
        }

        /// The title of a machine's submenu: ">_ default · Running" (">_": docker commands go to it).
        public func machineTitle(_ machine: Machine) -> String {
            if let create = runningCreate, create.machine == machine.name { return creatingTitle(create, now: Date()) }
            return "\(isDockerTarget(machine.name) ? ">_ " : "")\(shortened(machine.name)) · \(stateWord(machine.status))"
        }

        /// The items of a machine's submenu (none but Open while it is being created).
        public func machineItems(_ machine: Machine) -> [MachineItem] {
            if runningCreate?.machine == machine.name { return [.open] }
            return MachineItem.items(for: machine.status, busy: busy.contains(machine.name))
        }

        /// The running containers a Stop of this machine would stop; nil while they are not known.
        public func runningContainers(of machine: String) -> Int? { containers[machine].map { $0.filter(\.state.isRunning).count } }

        /// A create that runs now (M20): its machine may not be listed yet.
        public var runningCreate: DeskOperation? { operations.last { $0.kind == .create && !$0.state.isFinished } }

        /// docker commands go to this machine: its row carries `>_`.
        public func isDockerTarget(_ name: String) -> Bool {
            (dockerChoice.flatMap(DockerContextNaming.machine(of:)) ?? dockerTarget?.machine) == name
        }

        /// "default is stopped. docker commands wait for it." in the chosen machine's submenu while it is stopped (T7).
        public func dockerWaiting(_ machine: Machine) -> String? {
            guard machine.status == .stopped || machine.status == .error, dockerChoice.flatMap(DockerContextNaming.machine(of:)) == machine.name else { return nil }
            return DockerTarget.waitingSentence(machine: shortened(machine.name))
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
        /// A machine's Start or Stop (the one of the two its state offers; Stop asks first when it has running containers).
        case itemTapped(String)
        case itemFinished(String, TaskResult<[Machine]>)
        /// A machine's Restart.
        case restartTapped(String)
        /// "Stop default?" answered.
        case stopConfirmed
        case stopCancelled
        /// A machine's "Open in Colima Desk": the Machines page with it selected.
        case machineOpenTapped(String)
        /// The containers of a running machine were read (and its running pods, when Kubernetes is on).
        case containersLoaded(machine: String, TaskResult<[Container]>, pods: Int?)
        /// A container's Restart or Stop.
        case containerActionTapped(machine: String, id: String, ContainerAction)
        /// A project's Restart All or Stop All.
        case projectActionTapped(machine: String, project: String, ContainerAction)
        case containerActionFinished(machine: String, key: String, failure: String?)
        /// A container's Open in Browser item.
        case openPortTapped(URL)
        /// A container's Logs or Terminal: the window opens on that container's tab.
        case containerTabTapped(machine: String, id: String, MenuContainerTab)
        /// "N more in Colima Desk…" under the containers: the Containers page.
        case containersMoreTapped
        /// The Kubernetes line: the Pods page of that machine.
        case kubernetesTapped(String)
        case moreTapped
        case openTapped
        case settingsTapped
        case quitTapped
        case quitStopToggled(Bool)
        /// "Don't ask again" ticked or cleared (menubar-S36).
        case quitRememberToggled(Bool)
        /// The machines read at Quit, and the saved choice of Settings > General (ask when it could not be read).
        case quitDecided(TaskResult<[Machine]>, saved: DeskSettings.QuitMachines)
        case quitConfirmed
        case quitStopFinished(failure: String?)
        case quitAnywayTapped
        case pollTick
        case quitCancelled
        case windowCountChanged(Int)
        /// A machine's "Use for docker commands": docker commands in Terminal go to that machine.
        /// (The shell switches docker and stores the choice, T7: the menu never writes the target itself.)
        case useForDockerTapped(String)
        /// "Create Default Machine…" when there is no machine: the recommended machine, then the window shows its progress.
        case createDefaultTapped
        case createDefaultFinished(DeskError?)
        /// "Check for Updates…": the updater's own window answers (a copy that cannot update says so).
        case checkForUpdatesTapped
        /// An item of the Help submenu (the root runs it as the Help menu's item).
        case helpTapped(String)
        case delegate(Delegate)
    }

    public enum Delegate: Equatable, Sendable {
        /// The app root runs the Help menu item with this command id.
        case help(String)
        /// The app root has the shell make docker commands use this machine (the shell stores the choice and says so).
        case useForDocker(String)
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
    @Dependency(\.hostClient) var host
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.updatesClient) var updatesClient
    @Dependency(\.kubeClient) var kubeClient
    @Dependency(\.settingsClient) var settingsClient

    /// How long "Also stop the machines" waits before it says so (the operation limit is much longer).
    public static let quitStopLimit: Duration = .seconds(60)
    /// How often the menu reads the machines while the app runs (a machine can change outside the app).
    public static let pollInterval: Duration = .seconds(10)

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.containersWanted = true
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
                return readContainers(&state)
            case let .useForDockerTapped(machine):
                guard state.dockerTarget?.uses(machine) != true else { return .none }     // docker commands go there already
                return .send(.delegate(.useForDocker(machine)))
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
                if !starting, state.runningContainers(of: name) != 0 {
                    state.stopQuestion = name
                    return .none
                }
                return lifecycle(starting ? .start : .stop, name, &state)
            case .stopConfirmed:
                guard let name = state.stopQuestion else { return .none }
                state.stopQuestion = nil
                guard let machine = state.machines.first(where: { $0.name == name }), state.item(for: machine) == .stop else { return .none }
                return lifecycle(.stop, name, &state)
            case .stopCancelled:
                state.stopQuestion = nil
                return .none
            case let .restartTapped(name):
                guard let machine = state.machines.first(where: { $0.name == name }), machine.status == .running, !state.busy.contains(name) else { return .none }
                return lifecycle(.restart, name, &state)
            case let .machineOpenTapped(name):
                return open(NavigationRequest(page: .machines, selection: name))
            case let .containersLoaded(machine, result, pods):
                state.reading.remove(machine)
                // A machine that stopped meanwhile keeps nothing.
                guard state.machines.contains(where: { $0.name == machine && $0.status == .running }) else { return .none }
                switch result {
                case let .success(list):
                    state.containers[machine] = list.filter(\.state.isRunning)
                    state.readProblems[machine] = nil
                case let .failure(error):
                    state.readProblems[machine] = "Couldn't read the containers of \(machine). \((error as? DeskError ?? .wrap(error)).message)"
                }
                if let pods { state.pods[machine] = pods }
                return .none
            case let .containerActionTapped(machine, id, action):
                guard !state.containerBusy.contains(id) else { return .none }
                state.containerBusy.insert(id)
                state.containerProblem = nil
                return .run { [containersClient] send in
                    do {
                        switch action {
                        case .stop: try await containersClient.stop(machine, id)
                        default: try await containersClient.restart(machine, id)
                        }
                        await send(.containerActionFinished(machine: machine, key: id, failure: nil))
                    } catch {
                        await send(.containerActionFinished(machine: machine, key: id, failure: (error as? DeskError ?? .wrap(error)).message))
                    }
                }
            case let .projectActionTapped(machine, project, action):
                let key = "\(machine)/\(project)"
                guard !state.containerBusy.contains(key) else { return .none }
                state.containerBusy.insert(key)
                state.containerProblem = nil
                return .run { [containersClient] send in
                    do {
                        let results = try await containersClient.projectAction(machine, project, action == .stop ? .stop : .restart)
                        await send(.containerActionFinished(machine: machine, key: key, failure: results.compactMap(\.error).first.map { "\(project): \($0.message)" }))
                    } catch {
                        await send(.containerActionFinished(machine: machine, key: key, failure: (error as? DeskError ?? .wrap(error)).message))
                    }
                }
            case let .containerActionFinished(machine, key, failure):
                state.containerBusy.remove(key)
                state.containerProblem = failure
                return readContainers(of: [machine], &state)
            case let .openPortTapped(url):
                return .run { [host] _ in await host.openURL(url) }
            case let .containerTabTapped(machine, id, tab):
                return open(NavigationRequest(page: .containers, selection: tab.selection(id), machine: machine))
            case .containersMoreTapped:
                return open(NavigationRequest(page: .containers))
            case let .kubernetesTapped(machine):
                return open(NavigationRequest(page: .kubernetes, machine: machine))
            case let .itemFinished(name, .success(list)):
                state.busy.remove(name)
                state.machines = list
                state.containersWanted = true
                return readContainers(&state)
            case let .itemFinished(name, .failure(error)):
                state.busy.remove(name)
                state.problems[name] = (error as? DeskError ?? .wrap(error)).message
                // The machine keeps its state: read it again.
                return .run { [machines] send in await send(.loaded(TaskResult { try await machines.list() })) }
            case .checkForUpdatesTapped:
                return .run { [updatesClient] _ in await updatesClient.checkForUpdates() }
            case let .helpTapped(id):
                return .send(.delegate(.help(id)))
            case .moreTapped:
                return open(NavigationRequest(page: .machines))
            case .openTapped:
                return .send(.delegate(.openWindow))
            case .settingsTapped:
                return open(NavigationRequest(page: .settings))
            case .quitTapped:
                // Read the machines first: one may have changed outside the app since the menu last looked. The saved choice too
                // (menubar-S36): a settings file that cannot be read asks.
                guard !state.quitQuestion else { return .none }
                return .run { [machines, settingsClient] send in
                    async let saved = (try? await settingsClient.load())?.quitWithMachinesRunning ?? .ask
                    let list = await TaskResult { try await machines.list() }
                    await send(.quitDecided(list, saved: await saved))
                }
            case let .quitDecided(result, saved):
                if case let .success(list) = result { state.machines = list; state.phase = .loaded }
                guard state.quitNeedsQuestion else { return .send(.delegate(.terminate(stopMachines: false))) }
                // A machine starting or stopping always asks: quitting could leave it half done, whatever the saved choice.
                switch state.changingNames.isEmpty ? saved : .ask {
                case .keepRunning:
                    return .send(.delegate(.terminate(stopMachines: false)))
                case .stop:
                    // The question shows in its stopping state ("Stopping default…"); the app quits once they stop (the root fronts the window).
                    state.quitQuestion = true
                    state.stopOnQuit = true
                    state.rememberQuit = false
                    return stopForQuit(&state)
                case .ask:
                    state.quitQuestion = true
                    state.quitError = nil
                    return .none
                }
            case let .quitStopToggled(on):
                state.stopOnQuit = on
                return .none
            case let .quitRememberToggled(on):
                state.rememberQuit = on
                return .none
            case .quitConfirmed:
                let remembered: DeskSettings.QuitMachines? = state.rememberQuit ? (state.stopOnQuit ? .stop : .keepRunning) : nil
                guard state.stopOnQuit else {
                    state.quitQuestion = false
                    guard let remembered else { return .send(.delegate(.terminate(stopMachines: false))) }
                    // Saved before the app ends.
                    return .run { [settingsClient] send in
                        await Self.saveQuitChoice(remembered, settingsClient)
                        await send(.delegate(.terminate(stopMachines: false)))
                    }
                }
                return stopForQuit(&state, saving: remembered)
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
                // Cancel saves nothing and clears both boxes.
                state.quitQuestion = false
                state.stopOnQuit = false
                state.rememberQuit = false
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

    private enum CancelID: Hashable { case listener, load, poll, quitStop, containers(String) }

    private enum Lifecycle { case start, stop, restart }

    /// Starts, stops or restarts a machine from its submenu; the machine reads "Starting…" or "Stopping…" until the list is read again.
    private func lifecycle(_ kind: Lifecycle, _ name: String, _ state: inout State) -> Effect<Action> {
        state.busy.insert(name)
        state.problems[name] = nil
        if let i = state.machines.firstIndex(where: { $0.name == name }) { state.machines[i].status = kind == .start ? .starting : .stopping }
        if kind != .start { state.containers[name] = nil; state.pods[name] = nil }
        return .run { [machines] send in
            await send(.itemFinished(name, TaskResult {
                switch kind {
                case .start: try await machines.start(name)
                case .stop: try await machines.stop(name)
                case .restart: try await machines.restart(name)
                }
                return try await machines.list()
            }))
        }
    }

    /// Opens a page of the window (the navigator shows it, the root fronts the window).
    private func open(_ request: NavigationRequest) -> Effect<Action> {
        .run { [navigator] send in
            navigator.open(request)
            await send(.delegate(.openWindow))
        }
    }

    /// After a machine read: drop what stopped machines had, and read the containers of the running ones when the menu asked for them.
    private func readContainers(_ state: inout State) -> Effect<Action> {
        let running = Set(state.machines.filter { $0.status == .running }.map(\.name))
        state.containers = state.containers.filter { running.contains($0.key) }
        state.pods = state.pods.filter { running.contains($0.key) }
        state.readProblems = state.readProblems.filter { running.contains($0.key) }
        state.reading = state.reading.intersection(running)
        guard state.containersWanted else { return .none }
        state.containersWanted = false
        return readContainers(of: state.machines.filter { running.contains($0.name) }.map(\.name), &state)
    }

    /// Reads the containers (and the running pods, Kubernetes on) of these machines, each on its own: a slow engine holds only its own
    /// group, the others show as soon as they answer; the last known list stays with "Updating…" meanwhile.
    private func readContainers(of names: [String], _ state: inout State) -> Effect<Action> {
        let kubernetes = Set(state.machines.filter(\.kubernetes).map(\.name))
        return .merge(names.map { name in
            state.reading.insert(name)
            let withPods = kubernetes.contains(name)
            return .run { [containersClient, kubeClient] send in
                async let pods: Int? = withPods ? (try? await kubeClient.pods(name, nil))?.filter { $0.phase == "Running" }.count : nil
                let list = await TaskResult { try await containersClient.list(name) }
                await send(.containersLoaded(machine: name, list, pods: await pods))
            }
            .cancellable(id: CancelID.containers(name), cancelInFlight: true)
        })
    }

    /// Quit's "Also stop the machines": the question stays with "Stopping default…" until they stop (then the app quits) or one fails or
    /// the minute runs out (then Quit Anyway). `saving`: the answer of "Don't ask again", saved first.
    private func stopForQuit(_ state: inout State, saving remembered: DeskSettings.QuitMachines? = nil) -> Effect<Action> {
        guard !state.quitStopping else { return .none }
        state.quitStopping = true
        state.quitError = nil
        let names = state.machines.filter { $0.status == .running || $0.status == .starting }.map(\.name)
        return .run { [machines, clock, settingsClient] send in
            if let remembered { await Self.saveQuitChoice(remembered, settingsClient) }
            await send(.quitStopFinished(failure: await Self.stopAll(names, machines: machines, clock: clock)))
        }
        .cancellable(id: CancelID.quitStop, cancelInFlight: true)
    }

    /// Saves the answer of "Don't ask again" into the settings (read, change, save); settings that cannot be read are left alone, so a
    /// failed read never writes the defaults over the person's other choices.
    static func saveQuitChoice(_ choice: DeskSettings.QuitMachines, _ settingsClient: SettingsClient) async {
        guard var settings = try? await settingsClient.load() else { return }
        settings.quitWithMachinesRunning = choice
        try? await settingsClient.save(settings)
    }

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

    /// Reads the machines (where docker commands go is the shell's to read, T7); the rows already on show stay until the answer comes.
    private func load(_ state: inout State, keepShown: Bool = false) -> Effect<Action> {
        if state.phase != .loaded, !keepShown { state.phase = .loading }
        return .run { [machines] send in
            await send(.loaded(await TaskResult { try await machines.list() }))
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }
}

/// An item of the status menu's Help submenu.
public struct MenuBarHelpItem: Equatable, Identifiable, Sendable {
    public var id: String
    public var title: String
    public init(id: String, title: String) { self.id = id; self.title = title }
}
