import ComposableArchitecture
import DeskKit
import Foundation

/// The Machines page: the list of Colima machines, lifecycle actions with progress, and the detail of the selected one.
@Reducer
public struct MachinesFeature: Sendable {
    public enum Load: Equatable, Sendable {
        case loading
        case loaded
        case notInstalled
        case failed(DeskError)
    }

    public enum LifecycleAction: String, Equatable, Sendable {
        case start, stop, restart
        /// `colima stop --force`: offered once a stop failed.
        case forceStop

        var title: String {
            switch self {
            case .start: "Start"
            case .stop: "Stop"
            case .restart: "Restart"
            case .forceStop: "Force Stop"
            }
        }
    }

    /// The delete dialog.
    public struct DeleteRequest: Equatable, Sendable {
        public var name: String
        public var withData = false
        public init(name: String, withData: Bool = false) {
            self.name = name
            self.withData = withData
        }
    }

    /// A one-click create that failed: the detail keeps its steps with the failed one red, Colima's message, what to do and Try Again (T5).
    public struct CreateFailure: Equatable, Sendable {
        public var config: MachineConfig
        public var error: DeskError
        public var operation: DeskOperation?
        /// Colima left a partly made machine (it is listed): Try Again asks to delete it first.
        public var leftover: Bool
        public init(config: MachineConfig, error: DeskError, operation: DeskOperation?, leftover: Bool) {
            self.config = config
            self.error = error
            self.operation = operation
            self.leftover = leftover
        }

        /// Colima's message in plain words, ended, without the long command hint (the sheet's words).
        public var message: String { MachineFailureText.short(error) }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var load: Load = .loading
        public var machines: [Machine] = []
        /// The newest operation of each machine, by machine name.
        public var operations: [String: DeskOperation] = [:]
        /// Machines with a command in flight (their buttons are off).
        public var busy: Set<String> = []
        /// The name of the machine whose Docker context is the current one.
        public var dockerContextMachine: String?
        public var deleting: DeleteRequest?
        public var toast: String?
        /// The New / Edit machine sheet (owned by MachineSheetFeature).
        @Presents public var sheet: MachineSheetFeature.State?
        public var detail: MachineDetailFeature.State?
        /// A machine errors keep their text here until the next action on that machine.
        public var rowErrors: [String: String] = [:]
        /// The lifecycle command in flight per machine.
        public var inFlight: [String: LifecycleAction] = [:]
        /// A Start asked while the machine's stop still runs: it runs when the stop ends (nothing is lost, no wait needed).
        public var queued: [String: LifecycleAction] = [:]
        /// Machines whose stop failed: Force Stop is offered until the next action on them.
        public var forceStopOffered: Set<String> = []
        /// The row selected on this page. Local: selecting a row never changes the machine the other pages show; Show Containers
        /// does (ux-r2-13, like OrbStack).
        public var selectedMachine: String?
        /// The machine the other pages show (the toolbar picker): the first selection starts there.
        @SharedReader(.selectedMachine) public var shownMachine: String?
        /// Creates the page runs, by machine name (they outlive the sheet: Hide never stops one).
        public var creating: [String: MachineConfig] = [:]
        /// "work is running. docker commands in Terminal still go to default." [Use work] [Keep default]: a later machine never takes
        /// docker commands silently (D-037).
        public var useForDocker: String?
        /// Where docker commands go (the shell reads the Docker context): names the other app in the banner ("OrbStack", "Docker Desktop").
        @SharedReader(.dockerTarget) public var dockerTarget: DockerTarget?
        /// The person's choice for docker commands (T7; the shell writes it).
        @SharedReader(.dockerChoice) public var dockerChoice: String?
        /// The machine of that choice.
        public var chosenMachine: String? { dockerChoice.flatMap(DockerContextNaming.machine(of:)) }
        /// Machines whose "Use for docker" banner got Not now (kept in the app's settings suite, so a restart or an app launch does not ask
        /// again, T9); Settings and the toolbar chip can still switch.
        public var dockerNotNow: Set<String> = []
        /// The Mac's memory (the recommended default machine's caption).
        public var hostMemoryBytes: UInt64 = 16 << 30
        /// The time now, ticking each second while an operation runs (the row says "Starting Docker… 0:42").
        public var now: Date?
        /// When the page asked each create (the step view's time runs from the press, before the queue reports it).
        public var createStartedAt: [String: Date] = [:]
        /// "Stop creating default?" asked from the step view in the detail.
        public var cancelCreating: String?
        /// Machines whose create or start printed Colima's `done` (every step done) while the command still closes or the list still
        /// reads them starting: they show Running at once (item 5). Cleared when the list reads them running, or after 15 s.
        public var doneEdge: [String: Date] = [:]
        /// The one notice before Kubernetes is turned on or off for a running machine (T2, T4), from the Info row or the Edit sheet.
        public var kubernetesNotice: KubernetesNotice?
        /// A create whose last step set up docker commands keeps its steps, every one done, for a moment (`doneHold`) before the detail
        /// switches to the running machine, so "docker commands use default" is seen (EV3-01). Its config, by machine name.
        public var createDoneShown: [String: MachineConfig] = [:]
        /// One-click creates that failed, by machine name (until Try Again or Close).
        public var createFailures: [String: CreateFailure] = [:]
        /// "Delete the partly made default and try again?" asked from the detail.
        public var retryCreating: String?
        /// The engine of Create Default Machine (D-039): read when the empty page shows, the one-click choice, Install Krunkit.
        public var engine = DefaultEngineFeature.State()
        /// Colima gone after first run: "What Colima Desk needs" with Install with Homebrew, as first run (D-040).
        public var tools = ToolsChecklistFeature.State()

        /// The page shows the tool list: Colima is not installed, or a read of the tools found Colima or docker gone (D-040).
        public var showsTools: Bool { load == .notInstalled || tools.readsMissing }

        public init(load: Load = .loading, machines: [Machine] = [], operations: [String: DeskOperation] = [:], dockerContextMachine: String? = nil,
                    selected: String? = nil, detail: MachineDetailFeature.State? = nil) {
            self.load = load
            self.machines = machines
            self.operations = operations
            self.dockerContextMachine = dockerContextMachine
            self.detail = detail
            self.selectedMachine = selected
        }

        public var runningCount: Int { rows.filter { $0.status == .running }.count }
        /// The rows: the listed machines, then a placeholder for each create Colima does not list yet ("work · Creating…"), each as the page
        /// shows it (a machine past Colima's `done` reads Running).
        public var rows: [Machine] {
            let listed = Set(machines.map(\.name))
            let pending = Set(creating.keys).union(operations.values.filter { $0.kind == .create && !$0.state.isFinished }.map(\.machine))
                .union(createFailures.keys)
            let placeholders = pending.subtracting(listed).sorted().map { name in
                // The config being created, never Colima's early report (item 4); a failed create reads Error until Try Again or Close.
                var machine = Machine(name: name, status: creating[name] == nil && createFailures[name] != nil ? .error : .starting)
                if let config = creating[name] ?? createFailures[name]?.config {
                    machine.cpus = config.cpus
                    machine.memoryBytes = Int64(config.memoryGiB * Double(1 << 30))
                    machine.diskBytes = Int64(config.diskGiB) << 30
                    machine.runtime = config.runtime
                    machine.vmType = config.vmType
                    machine.mountType = config.mountType
                }
                return machine
            }
            return (machines + placeholders).map(shown)
        }
        /// A machine as the page shows it: Running from Colima's `done` on, before the list reads it so.
        public func shown(_ machine: Machine) -> Machine {
            guard doneEdge[machine.name] != nil, machine.status != .running else { return machine }
            var machine = machine
            machine.status = .running
            return machine
        }
        /// The create the detail shows as steps (the row selected at once on Create), until the machine is running (T4).
        public func isCreating(_ name: String) -> Bool {
            if createDoneShown[name] != nil { return true }
            guard doneEdge[name] == nil else { return false }
            if let op = operations[name], op.kind == .create, !op.state.isFinished { return !op.stepsDone }
            return creating[name] != nil
        }
        /// The names being created, in row order ("1 machine · creating default").
        public var creatingNames: [String] { rows.map(\.name).filter(isCreating) }
        /// The step view of a create in the detail: the same facts and words as the sheet's.
        public func createFacts(_ name: String) -> CreateProgressFacts? {
            if let failure = createFailures[name] {
                let started = failure.operation?.started ?? createStartedAt[name] ?? Date(timeIntervalSince1970: 0)
                let ended = failure.operation?.steps.first { $0.status == .failed }?.finished ?? started
                return CreateProgressFacts(operation: failure.operation, config: failure.config, firstMachine: failure.config.activate, now: ended, started: started)
            }
            guard isCreating(name) else { return nil }
            let config = creatingConfig(name)
            let asked = createStartedAt[name]
            let op = operations[name].flatMap { op in op.kind == .create && (!op.state.isFinished || asked.map { op.started >= $0 } ?? true) ? op : nil }
            let started = op?.started ?? asked ?? now ?? Date(timeIntervalSince1970: 0)
            return CreateProgressFacts(operation: op, config: config, firstMachine: config.activate, now: max(now ?? started, started), started: started)
        }
        /// The config of a create the page runs (the recommended one when it came from elsewhere).
        public func creatingConfig(_ name: String) -> MachineConfig {
            creating[name] ?? createDoneShown[name] ?? createFailures[name]?.config ?? .recommended(name: name, hostMemoryBytes: hostMemoryBytes, activate: false)
        }
        /// The banner's line, e.g. "work is running. docker commands in Terminal still go to default."
        public var useForDockerLine: String? {
            guard let name = useForDocker else { return nil }
            guard dockerContextMachine != nil || dockerTarget?.isColima == true else { return "\(name) is running. docker commands in Terminal don't use Colima." }
            return "\(name) is running. docker commands in Terminal still go to \(dockerElsewhere)."
        }

        /// Where docker commands go: a Colima machine's name, else "not Colima" (Colima Desk never names another app).
        public var dockerElsewhere: String {
            if let machine = dockerContextMachine { return machine }
            return dockerTarget?.machine ?? DockerTargetWords.notColima
        }

        /// The detail's line while docker commands wait for this stopped chosen machine (T7): "default is stopped. docker commands wait for it."
        public func dockerWaitingLine(_ machine: Machine) -> String? {
            guard chosenMachine == machine.name, machine.status == .stopped || machine.status == .error,
                  !busy.contains(machine.name) else { return nil }
            return DockerTarget.waitingSentence(machine: machine.name)
        }

        /// The delete confirmation's words about docker commands when the chosen machine goes (T7): the choice goes with it.
        public func deleteDockerLine(_ name: String) -> String? {
            guard chosenMachine == name else { return nil }
            return " docker commands in Terminal use \(name) now; after the delete they don't use Colima until you pick another machine."
        }

        /// Not now was said for this machine.
        public func saidNotNow(_ machine: String) -> Bool {
            dockerNotNow.contains(machine)
        }
        /// Whether a row is a create Colima does not list yet.
        public func isPlaceholder(_ name: String) -> Bool { machine(name) == nil && rows.contains { $0.name == name } }
        public func machine(_ name: String) -> Machine? { machines.first { $0.name == name } }
        /// Start can be pressed while a stop runs: it is queued behind it. A stop the list still shows (Stopping) with nothing of the page in
        /// flight counts too: a late read of the page's own finished stop, or a stop from outside; the Start then waits for the list to read
        /// the machine stopped (never a disabled button that swallows the press).
        public func canQueueStart(_ name: String) -> Bool {
            guard queued[name] == nil else { return false }
            return inFlight[name] == .stop || (inFlight[name] == nil && !busy.contains(name) && machine(name)?.status == .stopping)
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case startWatching
        case watchTick
        case moveSelection(Int)
        case listLoaded(machines: [Machine], dockerContextMachine: String?)
        case listFailed(DeskError)
        case retry
        case select(String?)
        case lifecycle(LifecycleAction, String)
        case lifecycleFinished(LifecycleAction, String, DeskError?)
        case deleteTapped(String)
        case setDeleteWithData(Bool)
        case deleteConfirmed
        case deleteCancelled
        case deleteFinished(String, DeskError?)
        case operationsUpdated([DeskOperation])
        case createFinished(String, DeskError?)
        /// The done steps of a create were shown long enough (EV3-01): the detail switches to the running machine.
        case createDoneShownEnded(String)
        case tick(Date)
        case createDefaultTapped
        case createDefault(MachineConfig)
        case customizeDefaultTapped
        case useForDockerTapped
        /// Turn Kubernetes on or off for a machine (the Info row): a running machine asks first.
        case kubernetesSwitchTapped(String, on: Bool)
        case kubernetesNoticeConfirmed
        case kubernetesNoticeCancelled
        /// Runs the edit as the page's operation: the sheet closes, the detail shows the steps (T3).
        case applyEdit(MachineConfig)
        case editFinished(String, kubernetes: Bool?, DeskError?)
        case keepDockerTapped
        case useForDockerFinished(String, DeskError?)
        case createCleanedUp(String)
        /// Cancel… in the detail's step view; Keep Creating; Stop and Delete.
        case createCancelTapped(String)
        case createCancelKept
        case createCancelConfirmed
        /// The one-click create failed (no sheet shows it): `leftover` when Colima left a partly made machine.
        case createFailed(String, DeskError, leftover: Bool)
        /// Try Again in the detail's failed step view; Delete and Try Again; keep; Close.
        case createRetryTapped(String)
        case createRetryConfirmed
        case createRetryKept
        case createFailureClosed(String)
        /// A double-click on a row: a stopped machine starts (like OrbStack), any other row is selected.
        case rowDoubleClicked(String)
        case newMachineTapped
        /// Opens the New Machine sheet with a name (first run's and engine-off's Customize…, route `new?name=<n>`); the first machine is
        /// made docker's target (D-037).
        case newMachinePrefilled(name: String)
        case editTapped(String)
        case sheet(PresentationAction<MachineSheetFeature.Action>)
        case showContainers(String)
        case dismissToast
        case detail(MachineDetailFeature.Action)
        /// The empty page's engine line (D-039).
        case engine(DefaultEngineFeature.Action)
        /// The not-installed page's tool list.
        case tools(ToolsChecklistFeature.Action)
    }

    enum CancelID: Hashable { case operations, watch, create(String), tick, doneShown(String) }

    /// How long a create's done steps stay before the running machine shows (EV3-01: "docker commands use default" is seen).
    public static let doneHold: Duration = .milliseconds(600)

    /// The empty page's line: what a Colima machine is, against Docker Desktop and OrbStack (words §5).
    public static let emptyLine = "Colima runs Docker inside a small Linux machine on your Mac. The machine has a name, each machine has its own containers, and docker works only while it runs."

    /// How often the open page re-reads `colima list`, so a machine stopped or started outside the app shows without a manual refresh.
    static let watchInterval: Duration = .seconds(3)

    @Dependency(\.machinesClient) var machines
    @Dependency(\.operationsClient) var operations
    @Dependency(\.contextClient) var contexts
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.hostClient) var host
    @Dependency(\.date) var date
    /// The app's settings suite (set by the app root), where Not now is kept.
    @Dependency(\.defaultAppStorage) var settingsStore

    public init() {}

    public var body: some ReducerOf<Self> {
        Scope(state: \.engine, action: \.engine) { DefaultEngineFeature() }
        Scope(state: \.tools, action: \.tools) { ToolsChecklistFeature() }
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.hostMemoryBytes = host.memoryBytes()
                // The tools too: docker gone after first run shows the same list as Colima gone.
                return .merge(reload(), .send(.tools(.onAppear)), .run { [operations] send in
                    for await list in operations.updates() { await send(.operationsUpdated(list)) }
                }.cancellable(id: CancelID.operations, cancelInFlight: true))
            case .startWatching:
                return .run { send in
                    for await _ in clock.timer(interval: Self.watchInterval) { await send(.watchTick) }
                }.cancellable(id: CancelID.watch, cancelInFlight: true)
            case .watchTick:
                // A quiet re-read: a failure keeps the list on screen (the Refresh button and Retry show errors).
                guard case .loaded = state.load else { return .none }
                return .run { [machines, contexts] send in
                    guard let list = try? await machines.list() else { return }
                    let current = try? await contexts.dockerContexts().first { $0.isCurrent }?.name
                    await send(.listLoaded(machines: list, dockerContextMachine: current.flatMap { Self.machineName(forContext: $0, in: list) }))
                }
            case .onDisappear:
                // Leaving the page ends the update stream, the watch and the detail's reads. The clock goes too, and `now` with it, so
                // the next operations update on return starts a new ticker (the time froze at 0:20 after a visit to Pods, ev-or1).
                state.now = nil
                return .merge(.cancel(id: CancelID.operations), .cancel(id: CancelID.watch), .cancel(id: CancelID.tick),
                              state.detail == nil ? .none : .send(.detail(.onDisappear)))
            case let .moveSelection(offset):
                guard !state.machines.isEmpty else { return .none }
                let current = state.machines.firstIndex { $0.name == state.selectedMachine }
                let next = current.map { min(max($0 + offset, 0), state.machines.count - 1) } ?? (offset >= 0 ? 0 : state.machines.count - 1)
                let name = state.machines[next].name
                guard name != state.selectedMachine else { return .none }
                state.selectedMachine = name
                return syncDetail(&state)
            case let .listLoaded(list, contextMachine):
                state.load = .loaded
                state.machines = list
                // The `done` edge ends once Colima's list reads the machine running (or after 15 s: a list that never does is believed).
                for (name, at) in state.doneEdge where list.first(where: { $0.name == name })?.status == .running || date.now.timeIntervalSince(at) > 15 {
                    state.doneEdge[name] = nil
                }
                state.dockerContextMachine = contextMachine
                // The banner goes once docker uses the machine, or the machine stopped or went away.
                if let name = state.useForDocker {
                    let status = list.first { $0.name == name }?.status
                    if name == contextMachine || status == nil || status == .stopped { state.useForDocker = nil }
                }
                state.busy = state.busy.filter { name in list.contains { $0.name == name } }
                // A Start queued behind a listed stop (nothing of the page in flight) runs once the list reads the machine stopped.
                var due: [String] = []
                for name in state.queued.keys.sorted() where state.inFlight[name] == nil && !state.busy.contains(name) {
                    let status = list.first { $0.name == name }?.status
                    if status == .stopping { continue }
                    state.queued[name] = nil
                    // Running again, starting, or gone: nothing left to start.
                    if status == .stopped || status == .error { due.append(name) }
                }
                // A create's placeholder row stays selected (its detail is the step view).
                if state.selectedMachine == nil || !(state.rows.contains { $0.name == state.selectedMachine }) {
                    let shown = state.shownMachine.flatMap { name in list.first { $0.name == name }?.name }
                    let pick = shown ?? list.first { $0.name == "default" }?.name ?? list.first?.name
                    state.selectedMachine = pick
                }
                let sync = syncDetail(&state)
                guard !due.isEmpty else { return sync }
                return .merge([sync] + due.map { .send(.lifecycle(.start, $0)) })
            case let .listFailed(error):
                state.load = error.code == .colimaNotInstalled ? .notInstalled : .failed(error)
                state.machines = []
                state.detail = nil
                return .none
            case .retry:
                state.load = .loading
                return reload()
            case let .select(name):
                state.selectedMachine = name
                return syncDetail(&state)
            case let .lifecycle(kind, name):
                guard let machine = state.machine(name) else { return .none }
                if kind == .start, !state.busy.contains(name), machine.status == .stopping {
                    // The list still reads Stopping (a late read, or a stop from outside): queue the Start and read the list again now;
                    // it runs as soon as a read shows the machine stopped.
                    guard state.canQueueStart(name) else { return .none }
                    state.queued[name] = .start
                    return reload()
                }
                if state.busy.contains(name) {
                    // Start right after Stop: wait for the stop instead of dropping the press.
                    if kind == .start, state.canQueueStart(name) { state.queued[name] = .start }
                    return .none
                }
                state.busy.insert(name)
                state.inFlight[name] = kind
                state.rowErrors[name] = nil
                state.forceStopOffered.remove(name)
                return .run { [machines] send in
                    do {
                        switch kind {
                        case .start: try await machines.start(name)
                        case .stop: try await machines.stop(name)
                        case .restart: try await machines.restart(name)
                        case .forceStop: try await machines.forceStop(name)
                        }
                        await send(.lifecycleFinished(kind, name, nil))
                    } catch {
                        await send(.lifecycleFinished(kind, name, DeskError.wrap(error)))
                    }
                }
            case let .lifecycleFinished(kind, name, error):
                state.busy.remove(name)
                state.inFlight[name] = nil
                let next = state.queued.removeValue(forKey: name)
                if let error {
                    state.rowErrors[name] = MachineFailureText.sentence(error)
                    state.toast = "\(kind.title) of \(name) failed: \(MachineFailureText.sentence(error))"
                    if kind == .stop { state.forceStopOffered.insert(name) }
                    return reload()
                }
                if kind == .start || kind == .restart { offerDocker(&state, name) }
                // The app's own stop of the machine docker commands use (T7): they wait for it (never another app's name).
                if kind == .stop || kind == .forceStop, state.chosenMachine == name {
                    state.toast = "\(name) stopped. docker commands wait for it."
                }
                if let next { return .merge(reload(), .send(.lifecycle(next, name))) }
                return reload()
            case let .deleteTapped(name):
                guard !state.busy.contains(name), state.machine(name) != nil else { return .none }
                state.deleting = DeleteRequest(name: name)
                return .none
            case let .setDeleteWithData(on):
                state.deleting?.withData = on
                return .none
            case .deleteConfirmed:
                guard let request = state.deleting else { return .none }
                state.deleting = nil
                state.busy.insert(request.name)
                state.rowErrors[request.name] = nil
                return .run { [machines] send in
                    do {
                        try await machines.delete(request.name, request.withData)
                        await send(.deleteFinished(request.name, nil))
                    } catch {
                        await send(.deleteFinished(request.name, DeskError.wrap(error)))
                    }
                }
            case .deleteCancelled:
                state.deleting = nil
                return .none
            case let .deleteFinished(name, error):
                state.busy.remove(name)
                if let error {
                    state.rowErrors[name] = MachineFailureText.sentence(error)
                    state.toast = "Delete of \(name) failed: \(MachineFailureText.sentence(error))"
                } else {
                    state.toast = "Deleted \(name)"
                    state.operations[name] = nil
                }
                return reload()
            case let .operationsUpdated(list):
                var latest: [String: DeskOperation] = [:]
                for op in list.sorted(by: { $0.started < $1.started }) { latest[op.machine] = op }
                // Only a new operation or a changed state reads the list again; a progress line does not (one `colima list` per line
                // was hundreds once the download bar arrived, ux-r1-create-12).
                let changed = latest.mapValues { [$0.id.uuidString, $0.state.rawValue] } != state.operations.mapValues { [$0.id.uuidString, $0.state.rawValue] }
                var edge = false
                var holds: [String] = []
                for (name, op) in latest where [.create, .start, .restart, .edit].contains(op.kind) {
                    let before = state.operations[name]
                    if op.state == .failed || op.state == .cancelled || (before?.id != op.id && !op.stepsDone) {
                        state.doneEdge[name] = nil
                    } else if op.stepsDone, state.doneEdge[name] == nil, !op.state.isFinished || (before?.id == op.id && before?.stepsDone == false) {
                        // Colima printed `done`: Running now, not when the command has closed and the list caught up (item 5).
                        state.doneEdge[name] = date.now
                        edge = true
                        if op.kind == .create, op.steps.contains(where: { $0.step == .dockerCommands }), state.createDoneShown[name] == nil {
                            holds.append(name)
                            state.createDoneShown[name] = state.creatingConfig(name)
                        }
                    }
                }
                state.operations = latest
                // A failed one-click create whose operation arrives after the failure keeps its steps (the failed one red).
                for (name, op) in latest where op.kind == .create && op.state == .failed && state.createFailures[name] != nil {
                    state.createFailures[name]?.operation = op
                }
                if let name = state.sheet?.config.name, let op = latest[name], op.kind == .create, state.sheet?.phase != .form {
                    state.sheet?.operation = op
                }
                // The row's time ticks while an operation runs, and stops with the last one.
                let running = latest.values.contains { !$0.state.isFinished } || !state.creating.isEmpty
                let ticker: Effect<Action>
                if running, state.now == nil {
                    state.now = date.now
                    ticker = .run { [clock, date] send in
                        for await _ in clock.timer(interval: .seconds(1)) { await send(.tick(date.now)) }
                    }.cancellable(id: CancelID.tick, cancelInFlight: true)
                } else if !running, state.now != nil {
                    state.now = nil
                    ticker = .cancel(id: CancelID.tick)
                } else {
                    ticker = .none
                }
                // At Colima's done: the detail reads Running at once (State, Stop and Restart) and one list read follows now, not at the next poll.
                let sync = edge ? syncDetail(&state) : .none
                let hold: [Effect<Action>] = holds.map { name in
                    .run { [clock] send in
                        try await clock.sleep(for: Self.doneHold)
                        await send(.createDoneShownEnded(name))
                    }.cancellable(id: CancelID.doneShown(name), cancelInFlight: true)
                }
                return .merge([changed || edge ? reload() : .none, ticker, sync] + hold)
            case let .createDoneShownEnded(name):
                state.createDoneShown[name] = nil
                return syncDetail(&state)
            case let .tick(now):
                state.now = now
                return .none
            case let .createFinished(name, error):
                let config = state.creating.removeValue(forKey: name)
                state.createStartedAt[name] = nil
                if state.cancelCreating == name { state.cancelCreating = nil }
                let sheetShowsIt = state.sheet?.config.name == name && state.sheet?.phase != .form
                guard let error else {
                    state.doneEdge[name] = state.doneEdge[name] ?? date.now
                    state.toast = config?.activate == true ? "\(name) is ready. docker commands now use it." : "\(name) is ready"
                    if sheetShowsIt { state.sheet = nil }
                    if config?.activate != true { offerDocker(&state, name) }
                    state.selectedMachine = name
                    return .merge(reload(), .send(.select(name)))
                }
                if error.code == .cancelled {
                    // Stop and Delete: the partly made machine is deleted (S40).
                    if sheetShowsIt { state.sheet = nil }
                    state.busy.insert(name)
                    return .run { [machines] send in
                        if (try? await machines.list())?.contains(where: { $0.name == name }) ?? true { try? await machines.delete(name, true) }
                        await send(.createCleanedUp(name))
                    }
                }
                if sheetShowsIt {
                    // A fresh read says whether Colima left a partly made machine (the page's last read may be older than the failure).
                    return .merge(reload(), .run { [machines] send in
                        let leftover = (try? await machines.list())?.contains { $0.name == name } ?? false
                        await send(.sheet(.presented(.createFinished(error, leftover: leftover))))
                    })
                }
                // The detail keeps the steps with the failed one red, Colima's message in plain words, what to do and Try Again (T5);
                // a fresh read says whether Colima left a partly made machine.
                let failedOp = state.operations[name].flatMap { $0.kind == .create ? $0 : nil }
                state.createFailures[name] = CreateFailure(config: config ?? state.creatingConfig(name), error: error, operation: failedOp, leftover: false)
                state.toast = "Couldn't create \(name)."
                state.rowErrors[name] = MachineFailureText.short(error)
                return .merge(reload(), .run { [machines] send in
                    let leftover = (try? await machines.list())?.contains { $0.name == name } ?? false
                    await send(.createFailed(name, error, leftover: leftover))
                })
            case .createDefaultTapped:
                // Krunkit chosen but not installed: the line offers Install Krunkit or Apple Virtualization first (D-039).
                guard state.machines.isEmpty, state.creating.isEmpty, !state.engine.blocked else { return .none }
                return .send(.createDefault(state.engine.config(hostMemoryBytes: state.hostMemoryBytes, activate: true)))
            case let .createDefault(config):
                return runCreate(&state, config, deleteFirst: false)
            case .customizeDefaultTapped:
                return .send(.newMachinePrefilled(name: DefaultMachine.name))
            case .useForDockerTapped:
                guard let name = state.useForDocker else { return .none }
                state.useForDocker = nil
                return .run { [contexts] send in
                    do {
                        _ = try await contexts.useMachineContext(DockerContextNaming.contextName(of: name))
                        await send(.useForDockerFinished(name, nil))
                    } catch {
                        await send(.useForDockerFinished(name, DeskError.wrap(error)))
                    }
                }
            case .keepDockerTapped:
                // Not now: remembered for this machine, so a restart or the next launch does not ask again (T9).
                if let name = state.useForDocker {
                    state.dockerNotNow = loadNotNow().union([name])
                    @Shared(.appStorage(Self.notNowKey, store: settingsStore)) var stored = ""
                    $stored.withLock { $0 = state.dockerNotNow.sorted().joined(separator: "\n") }
                }
                state.useForDocker = nil
                return .none
            case let .useForDockerFinished(name, error):
                state.toast = error.map { "Couldn't switch docker commands to \(name): \($0.message)" } ?? "docker commands now go to \(name)."
                return reload()
            case let .createCleanedUp(name):
                state.busy.remove(name)
                state.operations[name] = nil
                return reload()
            case .newMachineTapped:
                state.sheet = MachineSheetFeature.State(mode: .create)
                let target = state.dockerContextMachine
                state.sheet?.dockerTarget = target
                return .none
            case let .newMachinePrefilled(name):
                // Customize…: the recommended settings with the name filled in (D-037), on the engine the page shows (D-039).
                state.sheet = MachineSheetFeature.State(mode: .create, config: state.engine.config(name: name, hostMemoryBytes: state.hostMemoryBytes, activate: state.machines.isEmpty))
                let engine = state.engine
                state.sheet?.engine = engine
                let target = state.dockerContextMachine
                state.sheet?.dockerTarget = target
                return .none
            case let .editTapped(name):
                state.sheet = MachineSheetFeature.State(mode: .edit(name))
                return .none
            case let .sheet(.presented(.delegate(.saved(name)))):
                // The same words as `cdesk machines create` and `edit` (m3-rev-1-05).
                state.toast = (state.sheet?.mode == .create ? "Created " : "Edited ") + name
                state.sheet = nil
                state.selectedMachine = name
                return .merge(reload(), .send(.select(name)))
            case .sheet(.presented(.delegate(.cancelled))):
                state.sheet = nil
                return .none
            case let .sheet(.presented(.delegate(.create(config)))):
                return runCreate(&state, config, deleteFirst: false)
            case let .sheet(.presented(.delegate(.tryAgain(config, deleteFirst)))):
                return runCreate(&state, config, deleteFirst: deleteFirst)
            case let .kubernetesSwitchTapped(name, on):
                guard let machine = state.machine(name), !state.busy.contains(name), machine.kubernetes != on else { return .none }
                if machine.status == .running {
                    state.kubernetesNotice = KubernetesNotice(machine: name, turningOn: on)
                    return .none
                }
                return switchKubernetes(&state, name, on: on)
            case .kubernetesNoticeCancelled:
                // Cancel changes nothing (the Edit sheet stays as it was).
                state.kubernetesNotice = nil
                return .none
            case .kubernetesNoticeConfirmed:
                guard let notice = state.kubernetesNotice else { return .none }
                state.kubernetesNotice = nil
                return switchKubernetes(&state, notice.machine, on: notice.turningOn)
            case let .applyEdit(config):
                let name = config.name
                guard !state.busy.contains(name) else { return .none }
                state.sheet = nil
                state.busy.insert(name)
                state.rowErrors[name] = nil
                state.selectedMachine = name
                let kubernetes: Bool? = state.machine(name).map { $0.kubernetes != config.kubernetes ? config.kubernetes : nil } ?? nil
                return .merge(syncDetail(&state), .run { [machines] send in
                    do {
                        try await machines.edit(config)
                        await send(.editFinished(name, kubernetes: kubernetes, nil))
                    } catch {
                        await send(.editFinished(name, kubernetes: kubernetes, DeskError.wrap(error)))
                    }
                })
            case let .editFinished(name, kubernetes, error):
                state.busy.remove(name)
                if let error {
                    state.rowErrors[name] = MachineFailureText.sentence(error)
                    state.toast = kubernetes.map { "Couldn't turn \($0 ? "on" : "off") Kubernetes for \(name): \(MachineFailureText.sentence(error))" }
                        ?? "Edit of \(name) failed: \(MachineFailureText.sentence(error))"
                } else {
                    state.toast = kubernetes.map { "Kubernetes is \($0 ? "on" : "off") for \(name)" } ?? "Edited \(name)"
                }
                return reload()
            case let .sheet(.presented(.delegate(.applyEdit(config)))):
                return .send(.applyEdit(config))
            case let .sheet(.presented(.delegate(.hide(name)))):
                // The create goes on; its row keeps the steps.
                state.sheet = nil
                state.selectedMachine = name
                return .none
            case let .sheet(.presented(.delegate(.stopCreating(name)))):
                return stopCreating(state, name)
            case let .createCancelTapped(name):
                guard state.isCreating(name) else { return .none }
                state.cancelCreating = name
                return .none
            case let .createFailed(name, _, leftover):
                state.createFailures[name]?.leftover = leftover
                return .none
            case let .createRetryTapped(name):
                guard let failure = state.createFailures[name] else { return .none }
                if failure.leftover {
                    state.retryCreating = name
                    return .none
                }
                state.createFailures[name] = nil
                return runCreate(&state, failure.config, deleteFirst: false)
            case .createRetryConfirmed:
                guard let name = state.retryCreating, let failure = state.createFailures[name] else { return .none }
                state.retryCreating = nil
                state.createFailures[name] = nil
                return runCreate(&state, failure.config, deleteFirst: true)
            case .createRetryKept:
                state.retryCreating = nil
                return .none
            case let .createFailureClosed(name):
                state.createFailures[name] = nil
                if state.machine(name) == nil { state.rowErrors[name] = nil }
                return syncDetail(&state)
            case let .rowDoubleClicked(name):
                state.selectedMachine = name
                let sync = syncDetail(&state)
                guard let machine = state.machine(name).map(state.shown), machine.status == .stopped || machine.status == .error,
                      !state.busy.contains(name), state.createFailures[name] == nil else { return sync }
                return .merge(sync, .send(.lifecycle(.start, name)))
            case .createCancelKept:
                state.cancelCreating = nil
                return .none
            case .createCancelConfirmed:
                guard let name = state.cancelCreating else { return .none }
                state.cancelCreating = nil
                return stopCreating(state, name)
            case .sheet:
                return .none
            case let .showContainers(name):
                return .run { [navigator] _ in navigator.open(NavigationRequest(page: .containers, machine: name)) }
            case .dismissToast:
                state.toast = nil
                return .none
            case .tools(.delegate(.ready)):
                // Colima is back (installed from the list or in Terminal): read the machines again (the empty page with Create Default Machine).
                state.load = .loading
                return reload()
            case .detail, .engine, .tools:
                return .none
            }
        }
        .ifLet(\.detail, action: \.detail) { MachineDetailFeature() }
        .ifLet(\.$sheet, action: \.sheet) { MachineSheetFeature() }
    }

    /// The key of the machines that got Not now (no dots: key-value observation refuses them).
    static let notNowKey = "machinesDockerNotNow"

    private func loadNotNow() -> Set<String> {
        @Shared(.appStorage(Self.notNowKey, store: settingsStore)) var stored = ""
        return Set(stored.split(separator: "\n").map(String.init))
    }

    /// Kubernetes on or off with the machine's other settings as they are (Colima applies it by starting the machine).
    private func switchKubernetes(_ state: inout State, _ name: String, on: Bool) -> Effect<Action> {
        guard !state.busy.contains(name) else { return .none }
        state.busy.insert(name)
        state.rowErrors[name] = nil
        return .run { [machines] send in
            do {
                var config = try await machines.config(name)
                config.kubernetes = on
                if !on { config.kubernetesVersion = nil }
                try await machines.edit(config)
                await send(.editFinished(name, kubernetes: on, nil))
            } catch {
                await send(.editFinished(name, kubernetes: on, DeskError.wrap(error)))
            }
        }
    }

    /// After a later machine is created or started while docker commands go elsewhere: ask, never switch silently (D-037).
    private func offerDocker(_ state: inout State, _ name: String) {
        // Never when the machine is already docker's target, and never again after Not now for it (T9).
        state.dockerNotNow = loadNotNow()
        guard state.dockerContextMachine != name, state.dockerTarget?.machine != name, !state.saidNotNow(name) else { return }
        state.useForDocker = name
    }

    /// Stop and Delete: cancels the queued or running create (a create not in the queue yet stops with its effect).
    private func stopCreating(_ state: State, _ name: String) -> Effect<Action> {
        guard let id = state.operations[name].flatMap({ $0.kind == .create && !$0.state.isFinished ? $0.id : nil }) else {
            return .merge(.cancel(id: CancelID.create(name)), .send(.createFinished(name, DeskError(.cancelled, "Cancelled"))))
        }
        return .run { [operations] _ in try? await operations.cancel(id) }
    }

    /// Runs a create in the page, so it outlives the sheet. Try Again over a partly made machine deletes it first. The new row is selected
    /// at once and its detail is the step view, ticking from the press (T4, T9).
    private func runCreate(_ state: inout State, _ config: MachineConfig, deleteFirst: Bool) -> Effect<Action> {
        var config = config
        // The first machine becomes the target of docker commands (D-037).
        if state.machines.isEmpty && state.creating.isEmpty { config.activate = true }
        state.creating[config.name] = config
        state.rowErrors[config.name] = nil
        state.doneEdge[config.name] = nil
        state.createDoneShown[config.name] = nil
        state.createFailures[config.name] = nil
        state.createStartedAt[config.name] = date.now
        state.selectedMachine = config.name
        let sync = syncDetail(&state)
        var ticker: Effect<Action> = .none
        if state.now == nil {
            state.now = date.now
            ticker = .run { [clock, date] send in
                for await _ in clock.timer(interval: .seconds(1)) { await send(.tick(date.now)) }
            }.cancellable(id: CancelID.tick, cancelInFlight: true)
        } else {
            state.now = date.now
        }
        return .merge(sync, ticker, .run { [machines, config] send in
            do {
                if deleteFirst { try await machines.delete(config.name, true) }
                try await machines.create(config)
                await send(.createFinished(config.name, nil))
            } catch {
                await send(.createFinished(config.name, DeskError.wrap(error)))
            }
        }
        .cancellable(id: CancelID.create(config.name)))
    }

    private func reload() -> Effect<Action> {
        .run { [machines, contexts] send in
            do {
                let list = try await machines.list()
                let current = try? await contexts.dockerContexts().first { $0.isCurrent }?.name
                await send(.listLoaded(machines: list, dockerContextMachine: current.flatMap { Self.machineName(forContext: $0, in: list) }))
            } catch {
                await send(.listFailed(DeskError.wrap(error)))
            }
        }
    }

    /// Colima names its Docker context `colima` for the default machine and `colima-<name>` for the others.
    static func machineName(forContext context: String, in list: [Machine]) -> String? {
        guard let name = DockerContextNaming.machine(of: context) else { return nil }
        return list.contains { $0.name == name } ? name : nil
    }

    /// Keeps the detail on the selected machine: created on a new selection, told about the new facts of the same one, dropped when nothing is selected.
    private func syncDetail(_ state: inout State) -> Effect<Action> {
        guard let name = state.selectedMachine, let machine = state.machine(name).map(state.shown) else {
            state.detail = nil
            return .none
        }
        if state.detail?.machine.name == name {
            return .send(.detail(.machineUpdated(machine)))
        }
        state.detail = MachineDetailFeature.State(machine: machine)
        return .send(.detail(.onAppear))
    }
}
