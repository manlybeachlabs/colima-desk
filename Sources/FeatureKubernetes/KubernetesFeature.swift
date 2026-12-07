import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Kubernetes page: Pods and Services of the selected machine (see docs/spec-kubernetes.md).
@Reducer
public struct KubernetesFeature: Sendable {
    public enum Section: String, CaseIterable, Equatable, Sendable { case pods, services }
    public enum PodTab: String, CaseIterable, Equatable, Sendable { case info, logs, terminal, stats }
    /// The order of the pods list (Sort & Filter menu): name, status (problems first), age (newest first).
    public enum PodSort: String, CaseIterable, Equatable, Sendable {
        case name, status, age
        public var title: String {
            switch self {
            case .name: "Name"
            case .status: "Status"
            case .age: "Age"
            }
        }
    }
    /// Which pods the list shows: all of them (the default, as OrbStack's lists open) or the running ones only.
    public enum PodFilter: String, CaseIterable, Equatable, Sendable {
        case all, running
        public var title: String { self == .all ? "All Pods" : "Running Only" }
    }

    /// The pod's Stats tab: `kubectl top pod`, read when the tab opens and every few ticks while it shows.
    public enum PodStats: Equatable, Sendable {
        case loading
        case usage(cpuMillicores: Int, memoryBytes: Int64)
        case noMetricsServer
        case notYet
        case failed(String)
    }

    /// Turn On Kubernetes in place (the page's off state): asked first, then the machine is edited with Kubernetes on.
    /// An Open that failed: what the detail says and kubectl's text for Details.
    public struct OpenFailure: Equatable, Sendable {
        public var serviceID: String
        public var words: String
        public var details: String
        public init(serviceID: String, words: String, details: String) { self.serviceID = serviceID; self.words = words; self.details = details }
    }

    public enum TurnOn: Equatable, Sendable {
        case asking(machine: String)
        case running(machine: String)
        /// The edit returned: the progress stays until the cluster's first answer (no flash of the off state in between).
        case reading(machine: String)
        case failed(machine: String, message: String)
        public var machine: String {
            switch self {
            case let .asking(machine), let .running(machine), let .reading(machine), let .failed(machine, _): machine
            }
        }
        /// The edit runs or the cluster is being read for the first time: the page shows the progress.
        public var isBusy: Bool {
            switch self {
            case .running, .reading: true
            case .asking, .failed: false
            }
        }
    }

    public enum Load: Equatable, Sendable {
        case idle, loading, loaded, off
        case failed(DeskError)
    }

    /// What one load brings back.
    public struct Snapshot: Equatable, Sendable {
        public var namespaces: [String]
        public var pods: [Pod]
        public var services: [KubeService]
        public var forwards: [PortForward]
        /// The machine this answer is for; an answer for another machine than the one on screen is dropped.
        public var machine: String?
        public init(namespaces: [String] = [], pods: [Pod] = [], services: [KubeService] = [], forwards: [PortForward] = [], machine: String? = nil) {
            self.machine = machine; self.namespaces = namespaces; self.pods = pods; self.services = services; self.forwards = forwards
        }
    }

    public struct Logs: Equatable, Sendable {
        public var podID: String
        public var lines: [LogLine] = []
        public var error: String?
        /// The stream ended (a pod that has printed nothing, or one that stopped).
        public var ended = false
        public init(podID: String, lines: [LogLine] = [], error: String? = nil) { self.podID = podID; self.lines = lines; self.error = error }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        @Shared(.selectedMachine) public var machine: String?
        /// Whether the picked machine's Docker is on: anything but `.running` shows the engine-off state instead of the lists (T12).
        @Shared(.engineState) public var engine: EngineState
        /// The first "not running" answer of a run of them while the engine still reads as running (the grace of `ResourcePhase.quietAfterStop`).
        public var unreachableSince: Date?
        public var loadedMachine: String?
        public var load: Load = .idle
        /// The page has an answer of its own (the cluster, Kubernetes off, or an error), shown even while the shell's engine state is unknown.
        /// The page's own answer (a list or an error). "Not running" is no answer while the shell has not said (`.unknown`): start on open
        /// may be about to start the machine, so the page shows nothing rather than a stopped frame (T12).
        public var hasAnswer: Bool {
            if case let .failed(error) = load, error.code == .machineNotRunning, engine == .unknown { return false }
            return load != .idle && load != .loading
        }
        /// The machine is still stopping (the read said it is not running, and Colima says `stopping`): the page says "Stopping…", not "stopped".
        public var machineStopping = false
        public var section: Section = .pods
        public var podTab: PodTab = .info
        public var namespaces: [String] = []
        /// nil is "All namespaces".
        public var namespace: String?
        public var pods: [Pod] = []
        public var services: [KubeService] = []
        public var forwards: [PortForward] = []
        public var selectedPod: String?
        public var selectedService: String?
        public var logs: Logs?
        public var pendingDelete: String?
        public var toast: String?
        /// The time pod ages are counted to: set on every load and tick (never read from the wall clock by the view).
        public var now = Date(timeIntervalSince1970: 0)
        /// Previous logs of the pod (the one before its last restart).
        public var previousLogs = false
        public var podSort: PodSort = .name
        public var podFilter: PodFilter = .all
        /// The fold of the finished pods is open (owner's last notes T2): folded at first, kept in the app's settings suite.
        public var inactiveOpen = false
        public var inactiveShown: Bool { InactiveFold.isShown(open: inactiveOpen, forced: podDetail.map(KubernetesPresentation.isFinished) ?? false) }
        /// The pods on show that have not finished, then the finished ones (Succeeded, Failed, Completed: a Job's pods) for the fold.
        public var activePods: [Pod] { visiblePods.filter { !KubernetesPresentation.isFinished($0) } }
        public var finishedPods: [Pod] { visiblePods.filter(KubernetesPresentation.isFinished) }
        /// The Stats tab's last answer, for `selectedPod`.
        public var podStats: PodStats?
        /// Ticks while the Stats tab shows (it reads again every `statsEveryTicks`).
        var statsTicks = 0
        /// The Terminal tab's shell opener (`KubeClient.exec`), set when the tab opens (the pane owns the session).
        public var terminalOpener: PodTerminalOpener?
        /// Turn On Kubernetes: the question, the edit running, or its failure.
        public var turnOn: TurnOn?
        /// True when `turnOn` turns Kubernetes off (the same notice and progress, the other way, T4).
        public var turningOff = false
        /// The last Open that failed, by service id: plain words, and kubectl's own text under Details (T5).
        public var openFailure: OpenFailure?
        /// The service the last Open was for.
        public var opening: String?

        /// `sidebar-pods` opens with `State(section: .pods)`, `sidebar-services` with `State(section: .services)`.
        public init(section: Section = .pods) { self.section = section }

        public var visiblePods: [Pod] {
            KubernetesPresentation.sorted(pods.filter { (namespace == nil || $0.namespace == namespace) && (podFilter == .all || $0.phase == "Running") }, by: podSort)
        }
        public var visibleServices: [KubeService] { services.filter { namespace == nil || $0.namespace == namespace } }
        public var scopeWord: String { namespace.map { "in \($0)" } ?? "in all namespaces" }
        public var subtitle: String {
            switch section {
            case .pods: "Pods · \(visiblePods.count) \(scopeWord)"
            case .services: "Services · \(visibleServices.count) \(scopeWord)"
            }
        }
        public var podDetail: Pod? { selectedPod.flatMap { id in pods.first { $0.id == id } } }
        public var serviceDetail: KubeService? { selectedService.flatMap { id in services.first { $0.id == id } } }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case machineChanged(String?)
        /// The shell's engine state changed (the view follows `engine`): a machine that starts under the page reads its cluster.
        case engineChanged
        /// A button of the engine-off state.
        case engineOff(EngineOffTap)
        /// Try Again's machines read while the shell could not read them (`EngineUnavailable`): its error, or nil.
        case machinesChecked(DeskError?)
        case reload
        case loaded(Result<Snapshot, DeskError>)
        case machineStatusChecked(MachineStatus?)
        case selectSection(Section)
        case setNamespace(String?)
        case selectPod(String?)
        case selectService(String?)
        case setPodTab(PodTab)
        case logLine(LogLine)
        case logsEnded(String)
        case logsFailed(String, DeskError)
        case retryLogs
        case setPreviousLogs(Bool)
        /// Every few seconds while the page is on screen: refreshes the age clock, looks at the forwards, reads the cluster again now and then.
        case tick
        case forwardsChecked([PortForward])
        /// The machine's Docker event stream ended (the engine went away) or came back: read the cluster again.
        case eventsReloadDue
        case reloadQuietly
        case openMachinesTapped
        case stopForward(String)
        case forwardStopped(String, Result<String, DeskError>)
        case deleteTapped
        case deleteConfirmed
        case deleteCancelled
        case deleted(String, Result<String, DeskError>)
        case openService(String, port: Int?)
        case forwarded(Result<PortForward, DeskError>)
        /// A forward that ended by itself (gone from the list without Stop): kubectl's last words, from `portForwardFailure`.
        case forwardEnded(PortForward, String)
        case enableTapped
        case openSelection(String)
        case setPodSort(PodSort)
        case setPodFilter(PodFilter)
        /// The Finished header of Pods: shows or folds the finished pods (kept per page).
        case inactiveFoldToggled
        case statsLoaded(podID: String, Result<PodMetrics, DeskError>)
        case turnOnTapped
        /// Turn Kubernetes off (the toolbar's power button): the same notice and progress, the other way (T4).
        case turnOffTapped
        case turnOnConfirmed
        case turnOnCancelled
        case turnOnFinished(machine: String, DeskError?)
        case dismissToast
        /// A menu command of `KubernetesCommands` (the root forwards the id).
        case menuCommand(String)
    }

    enum CancelID { case watch, logs, toast, load, tick, events, stats, turnOn }

    /// The app setting that keeps the fold of the finished pods open.
    public static let inactiveOpenKey = "podsInactiveOpen"

    /// The Stats tab reads `kubectl top` every this many ticks (metrics-server samples every 15 s or so).
    static let statsEveryTicks = 3

    public static let tickInterval: Duration = .seconds(2)
    /// A wait before the Docker events stream is asked for again after it ended.
    static let reconnectAfter: Duration = .seconds(5)

    /// The pod log starts with its last lines, then follows.
    public static let logsTail = 500

    /// The selection string the Navigator sends to the Machines page: "edit/<machine>?kubernetes=on".
    /// CONTRACT-REQUEST: the Machines page and the shell must read this form (asked of the coordinator).
    public static func enableRequest(machine: String) -> NavigationRequest {
        NavigationRequest(page: .machines, selection: "edit/\(machine)?kubernetes=on", machine: machine)
    }

    @Dependency(\.kubeClient) var kube
    @Dependency(\.hostClient) var host
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.machinesClient) var machines
    @Dependency(\.defaultAppStorage) var settings

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.inactiveOpen = settings.bool(forKey: Self.inactiveOpenKey)
                let machineWatch = Effect<Action>.run { [machine = state.$machine] send in
                    for await value in machine.publisher.values { await send(.machineChanged(value)) }
                }.cancellable(id: CancelID.watch, cancelInFlight: true)
                state.now = date.now
                let ticker = Effect<Action>.run { [clock] send in
                    for await _ in clock.timer(interval: Self.tickInterval) { await send(.tick) }
                }.cancellable(id: CancelID.tick, cancelInFlight: true)
                let watch = Effect<Action>.merge(machineWatch, ticker, events(state.machine))
                // A machine known to be off is not asked: the engine-off state speaks (no Loading, no "Machine is stopped" in between).
                if state.engine.isKnownOff { return watch }
                // Back on a page that was read before: show what it had (or its error) and read again without the loading screen, so a machine that
                // stopped or came back meanwhile shows its new state instead of the old one.
                if state.loadedMachine == state.machine, state.load != .idle, state.load != .loading { return .merge(watch, startLoad(&state, state.machine, quiet: true)) }
                if state.loadedMachine == state.machine, state.load != .idle { return watch }
                return .merge(watch, startLoad(&state, state.machine))

            case .onDisappear:
                state.logs = nil
                state.podTab = .info
                state.terminalOpener = nil
                state.podStats = nil
                state.toast = nil
                // A load cut off here starts again when the page comes back.
                if state.load == .loading { state.load = .idle }
                return .merge(.cancel(id: CancelID.watch), .cancel(id: CancelID.tick), .cancel(id: CancelID.events), .cancel(id: CancelID.logs), .cancel(id: CancelID.toast), .cancel(id: CancelID.load),
                              .cancel(id: CancelID.stats))

            case let .machineChanged(machine):
                guard machine != state.loadedMachine else { return .none }
                state.namespace = nil
                state.selectedPod = nil
                state.selectedService = nil
                state.pendingDelete = nil
                state.podTab = .info
                state.logs = nil
                state.previousLogs = false
                state.terminalOpener = nil
                state.podStats = nil
                if state.turnOn?.isBusy != true { state.turnOn = nil }
                state.pods = []; state.services = []; state.namespaces = []
                return .merge(.cancel(id: CancelID.logs), events(machine), startLoad(&state, machine))

            case .reload:
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return EngineUnavailable.retry(Action.machinesChecked) }
                return startLoad(&state, state.machine)

            case .engineChanged:
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return startLoad(&state, nil) }
                guard state.engine.isRunning || EngineUnavailable.error(state.engine) != nil else {
                    if state.load == .loading { state.load = .idle }
                    return .cancel(id: CancelID.load)
                }
                let shown = state.loadedMachine == state.machine && state.load != .idle && state.load != .loading
                return startLoad(&state, state.machine, quiet: shown)

            case let .engineOff(tap):
                return EngineOffEffect.run(tap, engine: state.engine, page: .kubernetes)

            case let .machinesChecked(error):
                guard let error, EngineUnavailable.error(state.engine) != nil, state.machine == nil else { return .none }
                state.load = .failed(error)
                return .none

            case let .loaded(.success(snapshot)):
                state.unreachableSince = nil
                state.machineStopping = false
                if let machine = snapshot.machine, machine != state.loadedMachine { return .none }
                // Forwards that ended by themselves since the last read: say why (the person did not stop them).
                let ended = applyForwards(&state, snapshot.forwards)
                state.now = date.now
                state.load = .loaded
                state.namespaces = snapshot.namespaces
                state.pods = snapshot.pods
                state.services = snapshot.services
                if let ns = state.namespace, !snapshot.namespaces.contains(ns) { state.namespace = nil }
                if let id = state.selectedPod, !snapshot.pods.contains(where: { $0.id == id }) { state.selectedPod = nil; state.logs = nil; state.podTab = .info }
                if let id = state.selectedService, !snapshot.services.contains(where: { $0.id == id }) { state.selectedService = nil }
                if case let .reading(machine) = state.turnOn, machine == snapshot.machine ?? state.machine {
                    state.turnOn = nil
                    return .merge(reportEnded(ended), showToast(&state, "Kubernetes is on for \(machine)"))
                }
                return reportEnded(ended)

            case .tick:
                state.now = date.now
                guard state.load == .loaded else { return .none }
                let kube = kube
                let machine = state.machine
                let forwards = Effect<Action>.run { send in
                    if let live = try? await kube.portForwards() { await send(.forwardsChecked(live.filter { $0.machine == machine })) }
                }
                guard state.podTab == .stats else { return forwards }
                state.statsTicks += 1
                guard state.statsTicks % Self.statsEveryTicks == 0 else { return forwards }
                return .merge(forwards, readStats(state))

            case .eventsReloadDue:
                guard state.load != .loading, state.load != .idle, !state.engine.isKnownOff else { return .none }
                // Read the machine list first: that is what tells the backend the machine stopped (it keeps the last answer for a few seconds).
                return .run { [machines] send in
                    _ = try? await machines.list()
                    await send(.reloadQuietly)
                }

            case .reloadQuietly:
                guard state.load != .loading, state.load != .idle, !state.engine.isKnownOff else { return .none }
                return startLoad(&state, state.machine, quiet: true)

            case let .forwardsChecked(live):
                return reportEnded(applyForwards(&state, live))

            case .openMachinesTapped:
                let machine = state.machine
                let navigator = navigator
                return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: machine)) }

            case let .setPreviousLogs(on):
                guard on != state.previousLogs, let pod = state.podDetail, let machine = state.machine else { return .none }
                state.previousLogs = on
                return startLogs(&state, machine: machine, pod: pod)

            case let .forwardEnded(forward, reason):
                return showToast(&state, "Forwarding localhost:\(forward.localPort) to \(forward.service):\(forward.remotePort) ended: \(reason)")

            case let .loaded(.failure(error)) where Self.quietCodes.contains(error.code) && Self.withinGrace(&state, now: date.now):
                // The machine stopped (or is stopping): not an error. The engine-off state speaks once the shell sees the stop; within
                // `ResourcePhase.quietAfterStop` of the first refusal what is shown stays (no "Machine is stopped" or error in between, T12).
                if state.load == .loading { state.load = .idle }
                return .none

            case let .loaded(.failure(error)) where error.code == .kubernetesOff && state.turnOn?.isBusy == true:
                // Turn On: a read while the machine restarts still says off (the progress stays); once the edit returned, off is a failure.
                if case let .reading(machine) = state.turnOn {
                    state.turnOn = .failed(machine: machine, message: "\(machine) restarted, but Kubernetes did not answer")
                    state.load = .off
                }
                return .none

            case let .loaded(.failure(error)):
                state.unreachableSince = nil
                if case .reading = state.turnOn { state.turnOn = nil }
                state.load = error.code == .kubernetesOff ? .off : .failed(error)
                state.pods = []; state.services = []
                guard error.code == .machineNotRunning, let machine = state.machine else { state.machineStopping = false; return .none }
                return .run { [machines] send in
                    let status = try? await machines.list().first { $0.name == machine }?.status
                    await send(.machineStatusChecked(status))
                }

            case let .machineStatusChecked(status):
                if case let .failed(error) = state.load, error.code == .machineNotRunning { state.machineStopping = status == .stopping } else { state.machineStopping = false }
                return .none

            case let .selectSection(section):
                state.section = section
                return section == .pods ? .none : stopLogs(&state)

            case let .setNamespace(namespace):
                state.namespace = namespace
                var effects: [Effect<Action>] = []
                if let id = state.selectedPod, state.visiblePods.contains(where: { $0.id == id }) == false { state.selectedPod = nil; effects.append(stopLogs(&state)) }
                if let id = state.selectedService, state.visibleServices.contains(where: { $0.id == id }) == false { state.selectedService = nil }
                return .merge(effects)

            case .inactiveFoldToggled:
                state.inactiveOpen = !state.inactiveShown
                settings.set(state.inactiveOpen, forKey: Self.inactiveOpenKey)
                // Folding hides the selected pod: the detail closes (no ghost selection).
                if !state.inactiveOpen, let pod = state.podDetail, KubernetesPresentation.isFinished(pod) { return .send(.selectPod(nil)) }
                return .none

            case let .selectPod(id):
                let id = id == state.selectedPod ? nil : id
                state.selectedPod = id
                state.previousLogs = false
                return stopLogs(&state)

            case let .selectService(id):
                state.selectedService = id == state.selectedService ? nil : id
                return .none

            case let .setPodTab(tab):
                guard tab != state.podTab, let pod = state.podDetail, let machine = state.machine else { return .none }
                // Leave the old tab (its stream or reads end; the terminal pane closes its session when it goes), then open the new one.
                let old = state.podTab
                var leaving: [Effect<Action>] = []
                if old == .logs { state.logs = nil; state.previousLogs = false; leaving.append(.cancel(id: CancelID.logs)) }
                if old == .stats { state.podStats = nil; leaving.append(.cancel(id: CancelID.stats)) }
                state.terminalOpener = nil
                state.podTab = tab
                switch tab {
                case .info:
                    return .merge(leaving)
                case .logs:
                    return .concatenate(.merge(leaving), startLogs(&state, machine: machine, pod: pod))
                case .terminal:
                    state.terminalOpener = PodTerminalOpener { [kube] size in
                        try await kube.exec(machine, pod.namespace, pod.name, nil, size)
                    }
                    return .merge(leaving)
                case .stats:
                    state.podStats = .loading
                    state.statsTicks = 0
                    return .concatenate(.merge(leaving), readStats(state))
                }

            case .retryLogs:
                guard state.podTab == .logs, let pod = state.podDetail, let machine = state.machine else { return .none }
                return startLogs(&state, machine: machine, pod: pod)

            case let .logLine(line):
                guard state.logs != nil else { return .none }
                state.logs?.lines.append(line)
                if let count = state.logs?.lines.count, count > 5000 { state.logs?.lines.removeFirst(count - 5000) }
                return .none

            case let .logsEnded(id):
                guard state.logs?.podID == id else { return .none }
                state.logs?.ended = true
                return .none

            case let .logsFailed(id, error):
                guard state.logs?.podID == id else { return .none }
                state.logs?.error = error.message
                state.logs?.ended = true
                return .none

            case let .stopForward(id):
                guard state.forwards.contains(where: { $0.id == id }) else { return .none }
                let kube = kube
                return .run { send in
                    do {
                        try await kube.stopPortForward(id)
                        await send(.forwardStopped(id, .success(id)))
                    } catch {
                        await send(.forwardStopped(id, .failure(DeskError.wrap(error))))
                    }
                }

            case let .forwardStopped(id, .success):
                state.forwards.removeAll { $0.id == id }
                return showToast(&state, "Stopped forwarding")

            case let .forwardStopped(_, .failure(error)):
                return showToast(&state, KubernetesPresentation.plainFailure("Couldn't stop forwarding", error))

            case .deleteTapped:
                guard let id = state.selectedPod else { return .none }
                state.pendingDelete = id
                return .none

            case .deleteCancelled:
                state.pendingDelete = nil
                return .none

            case .deleteConfirmed:
                guard let id = state.pendingDelete, let pod = state.pods.first(where: { $0.id == id }), let machine = state.machine else {
                    state.pendingDelete = nil
                    return .none
                }
                state.pendingDelete = nil
                let kube = kube
                return .run { send in
                    do {
                        try await kube.delete(machine, .pod, pod.namespace, pod.name)
                        await send(.deleted(pod.id, .success(pod.name)))
                    } catch {
                        await send(.deleted(pod.id, .failure(DeskError.wrap(error))))
                    }
                }

            case let .deleted(id, .success(name)):
                state.pods.removeAll { $0.id == id }
                var effects: [Effect<Action>] = []
                if state.selectedPod == id { state.selectedPod = nil; effects.append(stopLogs(&state)) }
                effects.append(showToast(&state, "Deleted pod \(name)"))
                // Read the cluster again: a controller replaces its pod at once, and a StatefulSet's keeps the name (`redis-0`), so a read that
                // already showed the replacement must not be undone by the removal above (seen on the real tools, M4r).
                effects.append(.send(.reloadQuietly))
                return .merge(effects)

            case let .deleted(_, .failure(error)):
                return showToast(&state, KubernetesPresentation.plainFailure("Couldn't delete the pod", error))

            case let .openService(id, port):
                // A press that cannot start a forward is never silent (CASE-K8S-36): say why and what to do.
                guard let machine = state.machine else { return showToast(&state, "Could not open the service: no machine is selected. Choose a running machine on the Machines page") }
                guard let service = state.services.first(where: { $0.id == id }) else {
                    return showToast(&state, "Could not open the service: \(id) is no longer listed. Press Refresh and try again")
                }
                if let reason = KubernetesPresentation.cannotOpen(service) { return showToast(&state, reason) }
                guard let remote = port ?? service.ports.first(where: { $0.proto == "TCP" })?.port else {
                    return showToast(&state, "\(service.name) has no TCP port to open")
                }
                state.openFailure = nil
                state.opening = service.id
                let host = host
                if let existing = state.forwards.first(where: { $0.machine == machine && $0.namespace == service.namespace && $0.service == service.name && $0.remotePort == remote }) {
                    // The forward may have died since the last read: ask before opening a dead port.
                    let kube = kube
                    return .run { send in
                        let live = (try? await kube.portForwards()) ?? []
                        if live.contains(where: { $0.id == existing.id }) {
                            await host.openURL(Self.url(existing.localPort, remotePort: remote))
                            return
                        }
                        await send(.forwardsChecked(live.filter { $0.machine == machine }))
                        await Self.startForward(kube, host, machine, service, remote, send)
                    }
                }
                let kube = kube
                return .run { send in await Self.startForward(kube, host, machine, service, remote, send) }

            case let .forwarded(.success(forward)):
                state.forwards.append(forward)
                return showToast(&state, "Forwarding localhost:\(forward.localPort) to \(forward.service):\(forward.remotePort)")

            case let .forwarded(.failure(error)):
                // Plain words in the toast; kubectl's own text only under Details in the service's detail (T5).
                let service = (state.opening ?? state.selectedService).flatMap { id in state.services.first { $0.id == id } }
                let name = service?.name ?? "the service"
                let words = KubernetesPresentation.forwardFailure(service: name, error)
                if let id = service?.id { state.openFailure = OpenFailure(serviceID: id, words: words, details: error.message) }
                return showToast(&state, words)

            case let .setPodSort(sort):
                state.podSort = sort
                return .none

            case let .setPodFilter(filter):
                state.podFilter = filter
                guard let id = state.selectedPod, !state.visiblePods.contains(where: { $0.id == id }) else { return .none }
                state.selectedPod = nil
                return stopLogs(&state)

            case let .statsLoaded(podID, result):
                guard state.selectedPod == podID, state.podTab == .stats else { return .none }
                switch result {
                case let .success(.usage(cpu, memory)): state.podStats = .usage(cpuMillicores: cpu, memoryBytes: memory)
                case .success(.noMetricsServer): state.podStats = .noMetricsServer
                case .success(.notYet): state.podStats = .notYet
                case let .failure(error): state.podStats = .failed(error.message)
                }
                return .none

            case .turnOnTapped:
                guard let machine = state.machine else { return .none }
                if state.turnOn?.isBusy == true { return .none }
                state.turningOff = false
                state.turnOn = .asking(machine: machine)
                return .none

            case .turnOffTapped:
                guard let machine = state.machine else { return .none }
                if state.turnOn?.isBusy == true { return .none }
                state.turningOff = true
                state.turnOn = .asking(machine: machine)
                return .none

            case .turnOnCancelled:
                // Cancel changes nothing.
                if case .asking = state.turnOn { state.turnOn = nil; state.turningOff = false }
                return .none

            case .turnOnConfirmed:
                guard case let .asking(machine) = state.turnOn else { return .none }
                state.turnOn = .running(machine: machine)
                let on = !state.turningOff
                return .run { [machines] send in
                    do {
                        var config = try await machines.config(machine)
                        config.kubernetes = on
                        if !on { config.kubernetesVersion = nil }
                        try await machines.edit(config)
                        await send(.turnOnFinished(machine: machine, nil))
                    } catch {
                        await send(.turnOnFinished(machine: machine, DeskError.wrap(error)))
                    }
                }
                .cancellable(id: CancelID.turnOn, cancelInFlight: true)

            case let .turnOnFinished(machine, error):
                guard state.turnOn?.machine == machine else { return .none }
                if state.turningOff {
                    // Off: the pages say Kubernetes is off and offer Turn On (T4).
                    state.turnOn = nil
                    state.turningOff = false
                    if let error { return showToast(&state, KubernetesPresentation.plainFailure("Couldn't turn off Kubernetes for \(machine)", error)) }
                    state.pods = []
                    state.services = []
                    state.selectedPod = nil
                    state.selectedService = nil
                    state.load = .off
                    return showToast(&state, "Kubernetes is off for \(machine)")
                }
                if let error {
                    state.turnOn = .failed(machine: machine, message: error.message)
                    return .none
                }
                guard state.machine == machine else { state.turnOn = nil; return .none }
                // The machine runs with Kubernetes on: read the cluster; the progress stays until it answers.
                state.turnOn = .reading(machine: machine)
                return startLoad(&state, machine, quiet: true)

            case .enableTapped:
                guard let machine = state.machine else { return .none }
                let navigator = navigator
                return .run { _ in navigator.open(Self.enableRequest(machine: machine)) }

            case let .openSelection(selection):
                let parts = selection.split(separator: "/", maxSplits: 1).map(String.init)
                guard parts.count == 2 else { return .none }
                switch parts[0] {
                case "pods": state.section = .pods; state.selectedPod = parts[1]
                case "services": state.section = .services; state.selectedService = parts[1]
                default: break
                }
                return .none

            case .dismissToast:
                state.toast = nil
                return .none

            case let .menuCommand(id):
                switch id {
                case "kubernetes-refresh": return startLoad(&state, state.machine)
                case "kubernetes-pods": return .send(.selectSection(.pods))
                case "kubernetes-services": return .send(.selectSection(.services))
                case "kubernetes-logs": return state.section == .pods && state.podDetail != nil ? .send(.setPodTab(.logs)) : .none
                case "kubernetes-delete": return state.section == .pods && state.podDetail != nil ? .send(.deleteTapped) : .none
                case "kubernetes-terminal": return state.section == .pods && state.podDetail != nil ? .send(.setPodTab(.terminal)) : .none
                default: return .none
                }
            }
        }
    }

    /// Ports that speak TLS get https; the others http.
    static func url(_ port: Int, remotePort: Int? = nil) -> URL {
        let secure = [443, 8443].contains(remotePort ?? 0)
        return URL(string: "\(secure ? "https" : "http")://localhost:\(port)")!
    }

    static func startForward(_ kube: KubeClient, _ host: HostClient, _ machine: String, _ service: KubeService, _ remote: Int, _ send: Send<Action>) async {
        do {
            let forward = try await kube.portForward(machine, service.namespace, service.name, remote, nil)
            await send(.forwarded(.success(forward)))
            await host.openURL(url(forward.localPort, remotePort: remote))
        } catch {
            await send(.forwarded(.failure(DeskError.wrap(error))))
        }
    }

    /// Takes the live forwards of this machine into the state; returns those that were listed and are gone (ended without Stop).
    private func applyForwards(_ state: inout State, _ live: [PortForward]) -> [PortForward] {
        let ended = state.forwards.filter { old in !live.contains { $0.id == old.id } }
        state.forwards = live
        return ended
    }

    private func reportEnded(_ ended: [PortForward]) -> Effect<Action> {
        guard !ended.isEmpty else { return .none }
        return .run { [kube] send in
            for forward in ended {
                if let reason = await kube.portForwardFailure(forward.id) { await send(.forwardEnded(forward, reason)) }
            }
        }
    }

    /// The same mechanism as the Containers page: follow the machine's Docker events; the stream ending means the machine stopped
    /// (reload shows the stopped notice), and a reload before each reconnect shows the cluster when it is back.
    private func events(_ machine: String?) -> Effect<Action> {
        guard let machine else { return .cancel(id: CancelID.events) }
        return .run { [containersClient, clock] send in
            try await EngineEventsWatch.follow(machine, containers: containersClient, clock: clock, reconnectAfter: Self.reconnectAfter,
                                               event: {}, reload: { await send(.eventsReloadDue) })
        }
        .cancellable(id: CancelID.events, cancelInFlight: true)
    }

    /// Docker's answers that mean the machine is not running.
    static let quietCodes: Set<DeskError.Code> = [.dockerUnreachable, .machineNotRunning, .machineNotFound]

    /// True while a "not running" answer is quiet: the engine is known off, or the first such answer came less than 10 s ago.
    static func withinGrace(_ state: inout State, now: Date) -> Bool {
        if state.engine.isKnownOff { return true }
        let since = state.unreachableSince ?? now
        state.unreachableSince = since
        return now.timeIntervalSince(since) < ResourcePhase<Int>.quietAfterStop
    }

    private func startLoad(_ state: inout State, _ machine: String?, quiet: Bool = false) -> Effect<Action> {
        state.loadedMachine = machine
        guard let machine else {
            // No machine: the engine-off state speaks ("No Colima machine yet"); nothing to read. When the shell could not read the machines,
            // its error shows as the page's (never blank).
            state.load = EngineUnavailable.error(state.engine).map(Load.failed) ?? .idle
            return .cancel(id: CancelID.load)
        }
        guard !state.engine.isKnownOff else {
            if state.load == .loading { state.load = .idle }
            return .cancel(id: CancelID.load)
        }
        if !quiet { state.load = .loading }
        let kube = kube
        return .run { send in
            do {
                async let namespaces = kube.namespaces(machine)
                async let pods = kube.pods(machine, nil)
                async let services = kube.services(machine, nil)
                async let forwards = kube.portForwards()
                let snapshot = try await Snapshot(namespaces: namespaces, pods: pods, services: services, forwards: forwards.filter { $0.machine == machine }, machine: machine)
                await send(.loaded(.success(snapshot)))
            } catch {
                await send(.loaded(.failure(DeskError.wrap(error))))
            }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    private func startLogs(_ state: inout State, machine: String, pod: Pod) -> Effect<Action> {
        state.podTab = .logs
        state.logs = Logs(podID: pod.id)
        let kube = kube
        let previous = state.previousLogs
        return .run { send in
            do {
                for try await line in kube.logsTail(machine, pod.namespace, pod.name, nil, Self.logsTail, previous) { await send(.logLine(line)) }
                await send(.logsEnded(pod.id))
            } catch is CancellationError {
            } catch {
                await send(.logsFailed(pod.id, DeskError.wrap(error)))
            }
        }.cancellable(id: CancelID.logs, cancelInFlight: true)
    }

    /// Leaves the pod's Logs, Terminal and Stats tabs for Info (a new pod, the pod gone, the page left).
    private func stopLogs(_ state: inout State) -> Effect<Action> {
        state.logs = nil
        state.previousLogs = false
        state.podTab = .info
        state.terminalOpener = nil
        state.podStats = nil
        state.statsTicks = 0
        return .merge(.cancel(id: CancelID.logs), .cancel(id: CancelID.stats))
    }

    /// Reads the selected pod's figures (`kubectl top pod`).
    private func readStats(_ state: State) -> Effect<Action> {
        guard let pod = state.podDetail, let machine = state.machine else { return .none }
        let kube = kube
        return .run { send in
            do { await send(.statsLoaded(podID: pod.id, .success(try await kube.top(machine, pod.namespace, pod.name)))) }
            catch { await send(.statsLoaded(podID: pod.id, .failure(DeskError.wrap(error)))) }
        }
        .cancellable(id: CancelID.stats, cancelInFlight: true)
    }

    private func showToast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        let clock = clock
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.dismissToast)
        }.cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}

/// Opens the shell of the selected pod (`KubeClient.exec`) in the Terminal tab; the pane owns the session (view state).
public struct PodTerminalOpener: Equatable, Sendable {
    public var open: @Sendable (_ size: TerminalSize) async throws -> any TerminalSession
    public init(open: @escaping @Sendable (TerminalSize) async throws -> any TerminalSession) { self.open = open }
    public static func == (lhs: Self, rhs: Self) -> Bool { true }
}
