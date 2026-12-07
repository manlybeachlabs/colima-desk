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

    /// Start on open (T12, D-038): the machine the app opens on starts by itself when the setting is on, like Docker Desktop and OrbStack
    /// start their engine. The root sends the decision once the settings are read; until then a stopped machine is not shown as stopped
    /// (no stopped frame before the start).
    public enum OpenStart: Equatable, Sendable {
        /// The settings are not read yet.
        case waitingForSettings
        /// On: the first machines read starts the opening machine when it is stopped.
        case armed
        /// Decided (started, not needed, or off).
        case done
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
        /// Where docker commands in Terminal go (the shell is its only writer: read with every machines read and after every switch).
        @Shared(.dockerTarget) public var dockerTarget: DockerTarget?
        /// Start on open; `.done` unless the app root arms it.
        public var openStart: OpenStart = .done
        /// The machine start on open is starting (until its start returns): the engine shows it starting, never stopped.
        public var openStartMachine: String?
        /// When start on open asked for the start.
        public var openStartAt: Date?
        /// Start on open's start returned: the override ends with the next machines read (until then the machines read is the stale
        /// stopped one, and an operations update in between must not show a stopped frame).
        public var openStartReturned = false
        /// A "Use for docker" switch is running.
        public var dockerSwitching = false
        /// The chosen machine's context is being written back (T7), so one read does not ask twice.
        public var dockerRestoring = false
        /// The person's choice for docker commands (T7), as last read from the store; the shell is its only writer.
        @Shared(.dockerChoice) public var dockerChoice: String?
        /// The Docker contexts of the shell's last read (the shared target may be rewritten by another reader without them).
        public var dockerContexts: [String] = []
        /// The backend operations last seen (running and recently finished), for the engine state.
        var operations: [DeskOperation] = []
        /// Containers of the chosen machine whose health check fails.
        public var unhealthyContainers: Int
        /// Pods of the chosen machine that are not running and ready.
        public var podsNotRunning: Int
        /// The one-line toast at the foot of the window.
        public var toast: String?
        /// The engine block every Docker page's no-machine state shows (EV2-05): the Machines empty page's caption engine, (i) and links.
        public var engine = DefaultEngineFeature.State()
        /// The tool list every Docker page's not-installed state shows (EV2-06), with Install with Homebrew.
        public var tools = ToolsChecklistFeature.State()
        /// The machine picker's list is open.
        public var pickerPresented: Bool
        /// The docker chip's popover is open (the full sentence and "Use <machine> for docker commands").
        public var dockerPopoverPresented = false
        /// The last state seen of each backend operation (a change reloads the machines).
        var operationStates: [UUID: DeskOperation.State]
        /// The saved Settings choice of the machine the app opens on (nil: `default`).
        public var defaultMachine: String?
        /// How often the machines are read again, in seconds (the saved Settings choice; 0: not at all).
        public var refreshSeconds: Double
        /// The page on show has an item selected that can open in its own window (the root keeps it in step; parity C11).
        public var canOpenInNewWindow = false
        /// The project's home the build names (Help menu: Colima Desk Help, Report a Bug, Request a Feature show only with it).
        public var helpProject: URL?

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

        /// The machine the rules pick (the opening rule, shell-S05/S06, M24): the one chosen before while it exists, else the saved
        /// Settings choice while it exists, else the machine docker commands use, else `default`, else the first running one, else the first.
        public static func pick(_ machines: [Machine], keeping current: String?, defaultMachine: String? = nil, dockerMachine: String? = nil) -> String? {
            if let current, machines.contains(where: { $0.name == current }) { return current }
            if let defaultMachine, machines.contains(where: { $0.name == defaultMachine }) { return defaultMachine }
            if let dockerMachine, machines.contains(where: { $0.name == dockerMachine }) { return dockerMachine }
            if machines.contains(where: { $0.name == "default" }) { return "default" }
            return (machines.first { $0.status == .running } ?? machines.first)?.name
        }

        /// docker commands go to another place than the machine on show (T2, M10): the toolbar says so with a Use button.
        /// False while the target is unknown, or with no machine on show.
        public var pickerTargetDiffers: Bool {
            guard let target = dockerTarget, target.contextName != nil, let picked = currentMachine?.name, pickedCanServeDocker else { return false }
            return !target.uses(picked)
        }

        /// docker can be pointed at the machine on show only while it runs (Colima writes its context when it is up). During a create
        /// or a start (the first machine becomes docker's target by itself at the end, D-037) nothing offers "Use" for it.
        public var pickedCanServeDocker: Bool {
            guard let machine = currentMachine, machine.status == .running else { return false }
            return !operations.contains { !$0.state.isFinished && $0.machine == machine.name && ($0.kind == .create || $0.kind == .start) }
        }

        /// docker commands go to the machine on show: the picker carries the `>_` tag.
        public var pickerTargetSame: Bool {
            guard let target = dockerTarget, let picked = currentMachine?.name else { return false }
            return target.uses(picked)
        }

        /// The machine docker commands wait for (T7): the person's choice is a Colima machine that is stopped (or failed) and nothing runs on it.
        public var dockerWaitingFor: String? {
            guard let name = dockerChoice.flatMap(DockerContextNaming.machine(of:)), let machine = machines.first(where: { $0.name == name }) else { return nil }
            guard machine.status == .stopped || machine.status == .error else { return nil }
            return chosenBusy ? nil : name
        }

        /// An operation of the chosen machine runs, or Colima lists it starting or stopping: no choice is decided now.
        var chosenBusy: Bool {
            guard let name = dockerChoice.flatMap(DockerContextNaming.machine(of:)) else { return false }
            if machines.first(where: { $0.name == name })?.status.isBusy == true { return true }
            return operations.contains { !$0.state.isFinished && $0.machine == name }
        }

        /// A create that runs now (the picker and the menu bar show it: "work · Creating… 1:12").
        public var runningCreate: DeskOperation? {
            operations.last { $0.kind == .create && !$0.state.isFinished }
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
        /// The root decided start on open once the settings were read (setting or launch flag, never while first run shows).
        case startOnOpenDecided(Bool)
        /// The start that start on open asked for returned.
        case openStartFinished(machine: String, failure: DeskError?)
        /// The current Docker context was read (nil: unknown).
        case dockerTargetLoaded(DockerTarget?)
        /// "Use work" in the toolbar or "Use for docker" in the picker: docker commands in Terminal go to that machine.
        case useForDockerTapped(String)
        case dockerSwitched(machine: String, Result<ContextSwitch, DeskError>)
        /// The chosen machine's context was written back (T7), or could not be.
        case dockerRestored(machine: String, DeskError?)
        /// "Start default" where docker commands wait for the stopped chosen machine (chip popover).
        case startDockerMachineTapped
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
        /// The quiet docker chip after the picker was pressed: its popover opens (or closes).
        case dockerChipTapped
        case dockerPopoverPresentationChanged(Bool)
        case machinePicked(String)
        case manageMachinesTapped
        case newMachineTapped
        case retryTapped
        /// A menu command by id (`ShellCommands`): `shell-go-<item>`, `shell-toggle-sidebar`.
        case menuCommand(String)
        case navigated(NavigationRequest)
        case operationsChanged([DeskOperation])
        /// The toolbar's Open in New Window button (the root opens the window).
        case openInNewWindowTapped
        /// An item of the Help menu (parity B4).
        case helpTapped(HelpItem)
        /// Copy Diagnostics read the versions: the text to copy.
        case diagnosticsReady(String)
        /// Shows a toast (the root and the pages may send it).
        case showToast(String)
        case toastExpired
        /// The engine block of the engine-off pages (EV2-05).
        case engine(DefaultEngineFeature.Action)
        /// The tool list of the not-installed pages (EV2-06); everything back: the machines are read again.
        case tools(ToolsChecklistFeature.Action)
    }

    enum CancelID { case listeners, load, badges, toast, refresh, target }

    /// How long a toast stays.
    public static let toastDuration: Duration = .seconds(3)

    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.kubeClient) var kubeClient
    @Dependency(\.operationsClient) var operationsClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date
    @Dependency(\.hostClient) var host
    @Dependency(\.diagnosticsClient) var diagnostics
    @Dependency(\.engineClient) var engineClient

    public init() {}

    public var body: some ReducerOf<Self> {
        Scope(state: \.engine, action: \.engine) { DefaultEngineFeature() }
        Scope(state: \.tools, action: \.tools) { ToolsChecklistFeature() }
        Reduce { state, action in
            switch action {
            case .tools(.delegate(.ready)):
                state.load = .loading
                return loadMachines(state)
            case .engine, .tools:
                return .none
            case .onAppear:
                state.helpProject = diagnostics.projectURL()
                state.load = .loading
                // The engine a one-click create would use, read once for the engine-off pages' captions (`engineCapability`).
                let engines = engineClient
                return .merge(loadMachines(state), .run { _ in
                    let capability = await engines.capability(false)
                    @Shared(.engineCapability) var shared
                    $shared.withLock { $0 = capability }
                })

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
                return loadMachines(state)

            case let .startOnOpenDecided(on):
                guard state.openStart == .waitingForSettings else { return .none }
                state.openStart = on ? .armed : .done
                // The machines were read before the settings: decide now.
                if state.load == .loaded { return startOnOpen(&state) }
                updateEngineState(&state)
                return .none

            case let .openStartFinished(machine, failure):
                guard state.openStartMachine == machine else { return .none }
                state.openStartReturned = true
                if failure != nil {
                    // The start failed: the override ends now (the failure shows through the operations or the next read).
                    state.openStartReturned = false
                    state.openStartMachine = nil
                    state.openStartAt = nil
                }
                // A failed start shows through the operations (startFailed); read the machines for the result.
                return loadMachines(state)

            case let .dockerTargetLoaded(target):
                let previous = state.dockerTarget
                if target != state.dockerTarget { state.$dockerTarget.withLock { $0 = target } }
                if let target {
                    state.dockerContexts = target.contexts
                    if target.chosen != state.dockerChoice { state.$dockerChoice.withLock { $0 = target.chosen } }
                }
                return .merge(logDockerChange(from: previous, to: target, state), reconcileDocker(&state))

            case let .dockerRestored(machine, error):
                state.dockerRestoring = false
                let diagnostics = diagnostics, now = date.now
                let line = error.map { DockerChoice.logLine(machine, reason: "could not keep its context: \($0.message)", at: now) }
                    ?? DockerChoice.logLine(machine, reason: "context written back while \(machine) is stopped", at: now)
                return .merge(.run { _ in diagnostics.appendLog(line) }, loadDockerTarget(state))

            case .startDockerMachineTapped:
                state.dockerPopoverPresented = false
                guard let name = state.dockerWaitingFor else { return .none }
                let machinesClient = machinesClient
                return .run { _ in try? await machinesClient.start(name) }

            case let .useForDockerTapped(machine):
                state.pickerPresented = false
                state.dockerPopoverPresented = false
                guard !state.dockerSwitching, !(state.dockerTarget?.uses(machine) ?? false) else { return .none }
                state.dockerSwitching = true
                let contextClient = contextClient
                return .run { send in
                    do {
                        let result = try await contextClient.useMachineContext(DockerContextNaming.contextName(of: machine))
                        await send(.dockerSwitched(machine: machine, .success(result)))
                    } catch {
                        await send(.dockerSwitched(machine: machine, .failure(DeskError.wrap(error))))
                    }
                }

            case let .dockerSwitched(machine, .success):
                state.dockerSwitching = false
                let context = DockerContextNaming.contextName(of: machine)
                state.$dockerTarget.withLock { $0 = DockerTarget(contextName: context, chosen: context, contexts: $0?.contexts ?? [context]) }
                state.$dockerChoice.withLock { $0 = context }
                let diagnostics = diagnostics, line = DockerChoice.logLine(machine, reason: "chosen in Colima Desk", at: date.now)
                return .merge(show(&state, "docker commands now go to \(machine)."), loadDockerTarget(state), .run { _ in diagnostics.appendLog(line) })

            case let .dockerSwitched(machine, .failure(error)):
                state.dockerSwitching = false
                return .merge(show(&state, "Couldn't make docker commands use \(machine). \(error.message)"), loadDockerTarget(state))

            case let .machinesLoaded(.success(machines)):
                state.machines = machines
                state.load = .loaded
                endOpenStartIfReturned(&state)
                let picked = State.pick(machines, keeping: state.selectedMachine, defaultMachine: state.defaultMachine, dockerMachine: state.dockerTarget?.machine)
                if picked != state.selectedMachine { state.$selectedMachine.withLock { $0 = picked } }
                if state.openStart == .armed { return .merge(startOnOpen(&state), loadBadges(state), reconcileDocker(&state)) }
                updateEngineState(&state)
                return .merge(loadBadges(state), reconcileDocker(&state))

            case let .machinesLoaded(.failure(error)):
                state.machines = []
                state.load = .failed(error)
                endOpenStartIfReturned(&state)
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

            case .dockerChipTapped:
                state.dockerPopoverPresented.toggle()
                return .none

            case let .dockerPopoverPresentationChanged(presented):
                state.dockerPopoverPresented = presented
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
                return loadMachines(state)

            case let .menuCommand(id):
                if let item = HelpCommands.item(forCommand: id) { return .send(.helpTapped(item)) }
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
                let stopped = operations.first { $0.kind == .stop && $0.state == .succeeded && state.operationStates[$0.id]?.isFinished != true
                    && $0.machine == state.dockerChoice.flatMap(DockerContextNaming.machine(of:)) }
                state.operations = operations
                updateEngineState(&state)
                var log = logFinished(operations, state)
                // The app's own stop of the chosen machine (T7): docker commands wait for it (never another app's name).
                if let stopped { log = .merge(log, show(&state, "\(stopped.machine) stopped. docker commands wait for it.")) }
                let states = Dictionary(operations.map { ($0.id, $0.state) }, uniquingKeysWith: { _, last in last })
                guard states != state.operationStates else { return log }
                state.operationStates = states
                return .merge(log, loadMachines(state))

            case .openInNewWindowTapped:
                return .none

            case let .helpTapped(item):
                return help(item, state)

            case let .diagnosticsReady(text):
                let host = host
                return .merge(.run { _ in await host.copy(text) }, show(&state, "Copied diagnostics: versions only, no file paths or names."))

            case let .showToast(text):
                return show(&state, text)

            case .toastExpired:
                state.toast = nil
                return .none
            }
        }
    }

    /// Writes each operation that finished since the last update to the log file once (Help > Show Logs).
    /// (Read before `operationStates` takes the new update: an operation seen finished before is not written again.)
    private func logFinished(_ operations: [DeskOperation], _ state: State) -> Effect<Action> {
        let finished = operations.filter { $0.state.isFinished && state.operationStates[$0.id]?.isFinished != true }
        guard !finished.isEmpty else { return .none }
        let now = date.now
        let text = finished.map { OperationLogText.entry($0, finished: now) }.joined()
        let diagnostics = diagnostics
        return .run { _ in diagnostics.appendLog(text) }
    }

    /// The Help menu: links open in the browser, Show Logs reveals the app's log folder, Copy Diagnostics reads the versions of Colima and
    /// of each running machine's Docker, then copies them with the app's and macOS's.
    private func help(_ item: HelpItem, _ state: State) -> Effect<Action> {
        let host = host, diagnostics = diagnostics
        if let url = item.url(project: state.helpProject) { return .run { _ in await host.openURL(url) } }
        switch item {
        case .showLogs:
            return .run { _ in await host.revealInFinder(diagnostics.logFolder()) }
        case .copyDiagnostics:
            let machines = state.machines, target = state.dockerTarget, machinesClient = machinesClient
            return .run { send in
                let colima = try? await machinesClient.version()
                var facts: [Diagnostics.MachineFacts] = []
                for machine in machines {
                    let docker = machine.status == .running ? (try? await machinesClient.engineInfo(machine.name))?.version : nil
                    facts.append(.init(machine: machine, docker: docker))
                }
                await send(.diagnosticsReady(Diagnostics.text(app: diagnostics.appVersion(), macOS: diagnostics.macOSVersion(), colima: colima,
                                                              docker: target, machines: facts)))
            }
        default:
            return .none
        }
    }

    /// Start on open: the opening machine starts when it is stopped (never while a start or create runs), and the engine says
    /// "Starting default…" in this same step (no stopped frame).
    private func startOnOpen(_ state: inout State) -> Effect<Action> {
        state.openStart = .done
        guard let machine = state.currentMachine, machine.status == .stopped,
              !state.operations.contains(where: { !$0.state.isFinished && $0.machine == machine.name }) else {
            updateEngineState(&state)
            return .none
        }
        let name = machine.name
        state.openStartMachine = name
        state.openStartAt = date.now
        updateEngineState(&state)
        let machinesClient = machinesClient
        return .run { send in
            do {
                try await machinesClient.start(name)
                await send(.openStartFinished(machine: name, failure: nil))
            } catch {
                await send(.openStartFinished(machine: name, failure: DeskError.wrap(error)))
            }
        }
    }

    /// The first machines read after start on open's start returned ends the "starting" override (the read says running or stopped).
    /// The live backend's start can return before Colima lists the machine as starting (seen on the live gate: a stopped frame at
    /// 1.3 s): a read that still says stopped keeps the override; a failed start op shows through `derive` (startFailed) anyway.
    private func endOpenStartIfReturned(_ state: inout State) {
        guard state.openStartReturned else { return }
        if case .loaded = state.load, let name = state.openStartMachine,
           state.machines.first(where: { $0.name == name })?.status == .stopped,
           !state.operations.contains(where: { $0.machine == name && $0.state == .failed }) { return }
        state.openStartReturned = false
        state.openStartMachine = nil
        state.openStartAt = nil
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
        var engine = EngineState.derive(machines: machines, loadError: error, selected: state.selectedMachine, operations: state.operations, now: now)
        if case let .stopped(name, _) = engine {
            if name == state.openStartMachine {
                // Start on open asked for it and its operation is not seen yet: starting, not stopped.
                let started = state.openStartAt ?? Date(timeIntervalSince1970: 0)
                engine = .starting(machine: name, progress: OperationProgress(DeskOperation(kind: .start, machine: name, state: .running, started: started), now: started))
            } else if state.openStart != .done {
                // The settings decide whether it starts: show nothing yet rather than a stopped frame.
                engine = .unknown
            }
        }
        if engine != state.engineState { state.$engineState.withLock { $0 = engine } }
    }

    /// Reads the machines and where docker commands go, together: the target arrives first, so the opening rule can use it.
    private func loadMachines(_ state: State) -> Effect<Action> {
        let machinesClient = machinesClient, contextClient = contextClient, known = state.dockerTarget
        return .run { send in
            async let target = Self.readDockerTarget(contextClient)
            let machines: Result<[Machine], DeskError>
            do { machines = .success(try await machinesClient.list()) } catch { machines = .failure(DeskError.wrap(error)) }
            let read = await target
            if let read, read != known { await send(.dockerTargetLoaded(read)) }
            await send(.machinesLoaded(machines))
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    /// Reads where docker commands go again (after a switch).
    private func loadDockerTarget(_ state: State) -> Effect<Action> {
        let contextClient = contextClient, known = state.dockerTarget
        return .run { send in
            if let read = await Self.readDockerTarget(contextClient), read != known { await send(.dockerTargetLoaded(read)) }
        }
        .cancellable(id: CancelID.target, cancelInFlight: true)
    }

    /// The current Docker context as a target, with the stored choice and the contexts that exist; nil when the contexts cannot be read
    /// (unknown: nothing is said). A current context that names a missing one reads as no current context.
    static func readDockerTarget(_ contextClient: ContextClient) async -> DockerTarget? {
        // docker always has its `default` context: an empty list is an unreadable store (unknown, nothing is said).
        guard let contexts = try? await contextClient.dockerContexts(), !contexts.isEmpty else { return nil }
        let chosen = await contextClient.chosenDocker()
        return DockerTarget(contextName: contexts.first(where: \.isCurrent)?.name, chosen: chosen, contexts: contexts.map(\.name))
    }

    /// The choice rules after each read (T7, pure decisions in `DockerChoice`): a change made outside the app becomes the choice (or
    /// clears it when it is not Colima); the chosen machine stopped with its context gone gets it back, current, so docker commands
    /// wait for it (at launch too: the person ran `colima stop` while the app was closed).
    private func reconcileDocker(_ state: inout State) -> Effect<Action> {
        guard state.load == .loaded, let target = state.dockerTarget, !state.dockerContexts.isEmpty else { return .none }
        let chosen = state.dockerChoice, contexts = state.dockerContexts
        let chosenStatus = chosen.flatMap(DockerContextNaming.machine(of:)).flatMap { name in state.machines.first { $0.name == name }?.status }
        let busy = state.chosenBusy
        if let restore = DockerChoice.restores(chosen: chosen, contexts: contexts, chosenStatus: chosenStatus, busy: busy) {
            guard !state.dockerRestoring else { return .none }
            state.dockerRestoring = true
            let contextClient = contextClient
            return .run { send in
                do { try await contextClient.restoreMachineContext(restore); await send(.dockerRestored(machine: restore, nil)) }
                catch { await send(.dockerRestored(machine: restore, DeskError.wrap(error))) }
            }
        }
        guard let adopted = DockerChoice.adopt(chosen: chosen, current: target.contextName, contexts: contexts,
                                               chosenStatus: chosenStatus, busy: busy) else { return .none }
        state.$dockerTarget.withLock { $0 = target.choosing(adopted) }
        state.$dockerChoice.withLock { $0 = adopted }
        let contextClient = contextClient, diagnostics = diagnostics
        let words = adopted.map(DockerTargetWords.words(context:)) ?? DockerTargetWords.notColima
        let line = DockerChoice.logLine(words, reason: chosen == nil ? "kept as the choice" : "changed outside Colima Desk, kept as the choice", at: date.now)
        return .run { _ in
            await contextClient.rememberDocker(adopted)
            diagnostics.appendLog(line)
        }
    }

    /// One operations.log line per change of docker's current context the app sees (T7): "docker commands → default".
    private func logDockerChange(from previous: DockerTarget?, to target: DockerTarget?, _ state: State) -> Effect<Action> {
        guard let previous, let target, previous.contextName != target.contextName else { return .none }
        let words = target.contextName == nil ? "nowhere (its context is gone)" : target.words
        var reason: String?
        if let waiting = state.dockerWaitingFor, target.machine == waiting { reason = "\(waiting) is stopped, docker commands wait for it" }
        let diagnostics = diagnostics, line = DockerChoice.logLine(words, reason: reason, at: date.now)
        return .run { _ in diagnostics.appendLog(line) }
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
