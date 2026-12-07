import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Sort menu of the Networks page (parity N3): names and drivers A to Z first, dates newest first.
public enum NetworkSort: String, CaseIterable, Equatable, Sendable {
    case name, driver, created

    public var title: String {
        switch self {
        case .name: "Name"
        case .driver: "Driver"
        case .created: "Created"
        }
    }

    /// The direction a field starts in the first time it is picked.
    public var startsAscending: Bool { self != .created }
}

/// The Networks page: the networks of the selected machine, an inspect panel, create, delete and prune.
@Reducer
public struct NetworksFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case idle
            case loading
            case loaded
            case failed(DeskError)
        }

        @Shared(.selectedMachine) public var machine: String?
        /// Whether the picked machine's Docker is on: anything but `.running` shows the engine-off state instead of the list (T12).
        @Shared(.engineState) public var engine: EngineState
        /// The first `dockerUnreachable` of a run of them while the engine still reads as running (the grace of `ResourcePhase.quietAfterStop`).
        public var unreachableSince: Date?
        /// T12: the page waits for Docker after a start (the starting state shows until the first answer).
        var dockerWait: DockerWait?
        /// The start the page saw (a start that ends running begins `dockerWait`).
        var startSeen: DockerWait?
        public var phase: Phase = .idle
        public var networks: [Network] = []
        /// The machine `networks` was loaded for.
        public var loadedMachine: String?
        public var selection: Network.ID?
        public var filter = ""
        public var sort: NetworkSort = .name
        public var ascending = true
        public var confirmingDelete: Network.ID?
        /// A network with containers cannot be deleted: the dialog names them (the same dialog as a volume in use).
        public var blockedDelete: Network.ID?
        public var confirmingPrune = false
        public var isWorking = false
        /// A refused delete or prune, shown as a notice above the list.
        public var notice: DeskError?
        public var toast: String?
        @Presents public var create: CreateNetworkFeature.State?
        /// The fold of the unused networks is open (owner's last notes T2): folded at first, kept in the app's settings suite.
        public var inactiveOpen = false
        /// A search shows its matches inside the fold.
        public var inactiveForced: Bool { !filter.trimmingCharacters(in: .whitespaces).isEmpty }
        public var inactiveShown: Bool { InactiveFold.isShown(open: inactiveOpen, forced: inactiveForced || selectionInFold) }
        /// The selected network has no container (a new one): the fold shows it.
        public var selectionInFold: Bool { selected.map(Self.isUnused) ?? false }
        /// An unused network: no container on it and not one of Docker's own (bridge, host, none stay in the list, as OrbStack keeps them).
        public static func isUnused(_ network: Network) -> Bool { !network.isBuiltIn && network.containers.isEmpty }

        public init(phase: Phase = .idle, networks: [Network] = [], loadedMachine: String? = nil, selection: Network.ID? = nil, filter: String = "") {
            self.phase = phase
            self.networks = networks
            self.loadedMachine = loadedMachine
            self.selection = selection
            self.filter = filter
        }

        /// The rows after the search field, in the Sort menu's order.
        public var visibleNetworks: [Network] {
            let text = filter.trimmingCharacters(in: .whitespaces).lowercased()
            let shown = text.isEmpty ? networks : networks.filter { [$0.name, $0.driver, $0.subnet ?? ""].contains { $0.lowercased().contains(text) } }
            return Self.sorted(shown, by: sort, ascending: ascending)
        }

        static func sorted(_ list: [Network], by field: NetworkSort, ascending: Bool) -> [Network] {
            func byName(_ a: Network, _ b: Network) -> Bool { a.name.localizedStandardCompare(b.name) == .orderedAscending }
            let ordered = list.sorted { a, b in
                switch field {
                case .name: return byName(a, b)
                case .driver: return a.driver == b.driver ? byName(a, b) : a.driver < b.driver
                case .created: return a.created == b.created ? byName(b, a) : a.created < b.created
                }
            }
            return ascending ? ordered : ordered.reversed()
        }

        public var selected: Network? { selection.flatMap { id in networks.first { $0.id == id } } }
        public var blocked: Network? { blockedDelete.flatMap { id in networks.first { $0.id == id } } }
        public var deleting: Network? { confirmingDelete.flatMap { id in networks.first { $0.id == id } } }
        /// Networks a prune would remove.
        public var unused: [Network] { networks.filter { !$0.isBuiltIn && $0.containers.isEmpty } }
        /// The page has an answer of its own (a list or an error), shown even while the shell's engine state is unknown.
        public var hasAnswer: Bool { if case .failed = phase { true } else { phase == .loaded } }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case machineChanged
        case refreshTapped
        /// The shell's engine state changed (the view follows `engine`): a machine that starts under the page loads its list quietly.
        case engineChanged
        /// T12: ask Docker again while the page waits for it after a start.
        case dockerWaitRetryDue
        /// A button of the engine-off state.
        case engineOff(EngineOffTap)
        /// Try Again's machines read while the shell could not read them (`EngineUnavailable`): its error, or nil.
        case machinesChecked(DeskError?)
        /// The page is shown / hidden: follow the machine's Docker events while it shows (the same mechanism as the Containers page), so a machine
        /// that stops under an open page shows the stopped notice at once.
        case eventsStarted
        case eventsStopped
        case eventReceived
        case eventsReloadDue
        case listResponse(machine: String, Result<[Network], DeskError>)
        case select(Network.ID?)
        case closeDetail
        case filterChanged(String)
        /// The Unused header: shows or folds the networks with no container (kept per page).
        case inactiveFoldToggled
        /// A field of the Sort menu: a new field starts in its own direction; the same field again turns the direction round.
        case sortTapped(NetworkSort)
        case newTapped
        case create(PresentationAction<CreateNetworkFeature.Action>)
        case deleteTapped(Network.ID)
        case deleteConfirmed
        case deleteCancelled
        case blockedDismissed
        case blockedShowContainerTapped
        /// nil: the network was removed.
        case deleteResponse(id: Network.ID, DeskError?)
        case pruneTapped
        case pruneConfirmed
        case pruneCancelled
        case pruneResponse(Result<PruneResult, DeskError>)
        case copyIDTapped
        case openContainerTapped(String)
        case openMachinesTapped
        case dismissNotice
        case toastExpired
        /// A menu command of `NetworksCommands` (by id), forwarded by the app root.
        case menuCommand(String)
        /// ⌘⌫ on the page: delete the selected network (a built-in one is refused as always).
        case deleteSelectedTapped
    }

    private enum CancelID { case toast, load, events, eventsReload, dockerWait }

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)

    @Dependency(\.networksClient) var networksClient
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date.now) var now
    @Dependency(\.defaultAppStorage) var settings

    /// The app setting that keeps the fold of the unused networks open.
    public static let inactiveOpenKey = "networksInactiveOpen"

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.inactiveOpen = settings.bool(forKey: Self.inactiveOpenKey)
                // Coming back keeps the list (or the error of the same machine) on screen and refreshes it quietly (the machine may have stopped,
                // or started, meanwhile).
                _ = DockerWait.follow(state.engine, seen: &state.startSeen, now: now)
                return load(&state, quiet: true)
            case .engineChanged:
                if let wait = DockerWait.follow(state.engine, seen: &state.startSeen, now: now) {
                    state.dockerWait = wait
                } else if let wait = state.dockerWait, !wait.holds(state.engine) {
                    state.dockerWait = nil
                }
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return load(&state) }
                guard state.engine.isRunning || EngineUnavailable.error(state.engine) != nil else {
                    // Off: the engine-off state speaks; what was listed stays underneath for a quiet comeback.
                    if state.phase == .loading { state.phase = .idle }
                    return .cancel(id: CancelID.load)
                }
                return load(&state, quiet: true)
            case .dockerWaitRetryDue:
                guard let wait = state.dockerWait, wait.holds(state.engine), state.machine == wait.machine else { return .none }
                return load(&state, quiet: true)
            case let .engineOff(tap):
                return EngineOffEffect.run(tap, engine: state.engine, page: .networks)
            case let .machinesChecked(error):
                guard let error, EngineUnavailable.error(state.engine) != nil, state.machine == nil else { return .none }
                state.networks = []
                state.phase = .failed(error)
                return .none
            case .machineChanged:
                guard state.loadedMachine != state.machine else { return .none }
                state.dockerWait = nil
                state.selection = nil
                state.filter = ""
                state.notice = nil
                return load(&state)
            case .refreshTapped:
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return EngineUnavailable.retry(Action.machinesChecked) }
                return load(&state)
            case let .listResponse(machine, result):
                guard machine == state.machine else { return .none }
                switch result {
                case let .success(networks):
                    state.unreachableSince = nil
                    state.dockerWait = nil
                    state.networks = networks
                    state.loadedMachine = machine
                    state.phase = .loaded
                    if let selection = state.selection, !networks.contains(where: { $0.id == selection }) { state.selection = nil }
                case let .failure(error) where Self.quietCodes.contains(error.code):
                    // The machine stopped (or is stopping): not an error. The engine-off state speaks once the shell sees the stop; within
                    // `ResourcePhase.quietAfterStop` of the first refusal what is shown stays (no error screen in between, T12).
                    if state.phase == .loading { state.phase = .idle }
                    guard !state.engine.isKnownOff else { state.dockerWait = nil; return .none }
                    if state.engine.isRunning, state.dockerWait != nil || (state.networks.isEmpty && state.phase != .loaded) {
                        // T12: Colima says running and Docker does not answer yet (no list on screen): the starting state stays and the page
                        // asks again, up to `DockerWait.patience`.
                        if let wait = (state.dockerWait ?? DockerWait(machine: machine, since: now)).refused(at: now) {
                            state.dockerWait = wait
                            return .run { [clock] send in
                                try await clock.sleep(for: DockerWait.retryEvery)
                                await send(.dockerWaitRetryDue)
                            }
                            .cancellable(id: CancelID.dockerWait, cancelInFlight: true)
                        }
                        state.dockerWait = nil
                        state.unreachableSince = nil
                        state.networks = []
                        state.loadedMachine = machine
                        state.phase = .failed(error)
                        return .none
                    }
                    let since = state.unreachableSince ?? now
                    state.unreachableSince = since
                    if now.timeIntervalSince(since) >= ResourcePhase<[Network]>.quietAfterStop {
                        state.networks = []
                        state.loadedMachine = machine
                        state.phase = .failed(error)
                    }
                    return .none
                case let .failure(error):
                    state.dockerWait = nil
                    state.networks = []
                    state.loadedMachine = machine
                    state.phase = .failed(error)
                }
                return .none
            case .eventsStarted:
                guard let machine = state.machine else { return .cancel(id: CancelID.events) }
                return .run { [containersClient, clock] send in
                    // Reconnect after the stream ends or fails, until the page is hidden. The stream ending means the engine went away
                    // (the machine stopped, Docker restarted): reload at once, and again before each reconnect.
                    try await EngineEventsWatch.follow(machine, containers: containersClient, clock: clock,
                                                       event: { await send(.eventReceived) }, reload: { await send(.eventsReloadDue) })
                }
                .cancellable(id: CancelID.events, cancelInFlight: true)
            case .eventsStopped:
                return .merge(.cancel(id: CancelID.events), .cancel(id: CancelID.eventsReload))
            case .eventReceived:
                // Coalesce: a burst of events reloads once, after a quiet moment.
                return .run { [clock] send in
                    try await clock.sleep(for: Self.eventsCoalesce)
                    await send(.eventsReloadDue)
                }
                .cancellable(id: CancelID.eventsReload, cancelInFlight: true)
            case .eventsReloadDue:
                guard state.machine != nil, state.phase != .idle, state.phase != .loading else { return .none }
                return load(&state, quiet: true)
            case let .select(id):
                state.selection = state.selection == id ? nil : id
                return .none
            case .inactiveFoldToggled:
                guard !state.inactiveForced else { return .none }
                state.inactiveOpen = !state.inactiveShown
                settings.set(state.inactiveOpen, forKey: Self.inactiveOpenKey)
                // Folding hides the selected network: the detail closes (no ghost selection).
                if !state.inactiveOpen, state.selectionInFold { return .send(.closeDetail) }
                return .none

            case .closeDetail:
                state.selection = nil
                return .none
            case let .filterChanged(text):
                state.filter = text
                return .none
            case let .sortTapped(field):
                if state.sort == field { state.ascending.toggle() } else { state.sort = field; state.ascending = field.startsAscending }
                return .none
            case .newTapped:
                guard state.phase == .loaded, let machine = state.machine else { return .none }
                state.create = CreateNetworkFeature.State(machine: machine, takenNames: state.networks.map(\.name))
                return .none
            case let .create(.presented(.delegate(.created(network)))):
                state.networks.append(network)
                state.selection = network.id
                state.create = nil
                return showToast(&state, "Created \(network.name)")
            case .create:
                return .none
            case let .deleteTapped(id):
                guard let network = state.networks.first(where: { $0.id == id }), !network.isBuiltIn else { return .none }
                if !network.containers.isEmpty {
                    state.blockedDelete = id
                    return .none
                }
                state.confirmingDelete = id
                return .none
            case .blockedDismissed:
                state.blockedDelete = nil
                return .none
            case .blockedShowContainerTapped:
                guard let first = state.blocked?.containers.sorted().first else { return .none }
                state.blockedDelete = nil
                return .send(.openContainerTapped(first))
            case .deleteCancelled:
                state.confirmingDelete = nil
                return .none
            case .deleteConfirmed:
                guard let network = state.deleting, let machine = state.machine else { return .none }
                state.confirmingDelete = nil
                state.isWorking = true
                state.notice = nil
                return .run { [networksClient] send in
                    do { try await networksClient.remove(machine, network.id); await send(.deleteResponse(id: network.id, nil)) } catch { await send(.deleteResponse(id: network.id, DeskError.wrap(error))) }
                }
            case let .deleteResponse(id, error):
                state.isWorking = false
                if let error {
                    state.notice = error
                    return .none
                }
                let name = state.networks.first { $0.id == id }?.name ?? "network"
                state.networks.removeAll { $0.id == id }
                if state.selection == id { state.selection = nil }
                return showToast(&state, "Deleted \(name)")
            case .pruneTapped:
                guard state.phase == .loaded else { return .none }
                state.confirmingPrune = true
                return .none
            case .pruneCancelled:
                state.confirmingPrune = false
                return .none
            case .pruneConfirmed:
                guard let machine = state.machine else { return .none }
                state.confirmingPrune = false
                state.isWorking = true
                state.notice = nil
                return .run { [networksClient] send in
                    await send(.pruneResponse(Result { try await networksClient.prune(machine) }.mapError(DeskError.wrap)))
                }
            case let .pruneResponse(result):
                state.isWorking = false
                switch result {
                case let .success(pruned):
                    state.networks.removeAll { pruned.deleted.contains($0.name) }
                    if let selection = state.selection, !state.networks.contains(where: { $0.id == selection }) { state.selection = nil }
                    let count = pruned.deleted.count
                    return showToast(&state, count == 0 ? "No unused networks" : "Removed \(count) \(count == 1 ? "network" : "networks")")
                case let .failure(error):
                    state.notice = error
                    return .none
                }
            case .copyIDTapped:
                guard let id = state.selection else { return .none }
                return .run { [hostClient] _ in await hostClient.copy(id) }
            case let .openContainerTapped(name):
                guard let machine = state.machine else { return .none }
                return .run { [containersClient, navigator] _ in
                    let id = (try? await containersClient.list(machine))?.first { $0.name == name }?.id ?? name
                    navigator.open(NavigationRequest(page: .containers, selection: id))
                }
            case .openMachinesTapped:
                return .run { [navigator] _ in navigator.open(NavigationRequest(page: .machines)) }
            case .dismissNotice:
                state.notice = nil
                return .none
            case .toastExpired:
                state.toast = nil
                return .none
            case let .menuCommand(id):
                switch id {
                case NetworksCommands.new: return .send(.newTapped)
                case NetworksCommands.prune: return .send(.pruneTapped)
                case NetworksCommands.refresh: return .send(.refreshTapped)
                default: return .none
                }
            case .deleteSelectedTapped:
                guard let id = state.selection else { return .none }
                return .send(.deleteTapped(id))
            }
        }
        .ifLet(\.$create, action: \.create) { CreateNetworkFeature() }
    }

    /// Docker's answers that mean the machine is not running: quiet, never an error screen while the machine stops.
    static let quietCodes: Set<DeskError.Code> = [.dockerUnreachable, .machineNotRunning, .machineNotFound]

    /// Loads the list. A load from nothing (another machine, nothing loaded) shows Loading (the view shows it only after 300 ms); a quiet load
    /// (appear, events, engine back) keeps what is shown, list or error. A machine known to be off is not asked.
    private func load(_ state: inout State, quiet: Bool = false) -> Effect<Action> {
        guard let machine = state.machine, !state.engine.isKnownOff else {
            if state.machine == nil {
                state.networks = []
                state.loadedMachine = nil
            }
            if state.phase == .loading { state.phase = .idle }
            // The shell could not read the machines: its error shows as the page's (never blank).
            if state.machine == nil, let error = EngineUnavailable.error(state.engine) { state.phase = .failed(error) }
            return .cancel(id: CancelID.load)
        }
        let fromNothing = state.loadedMachine != machine || state.phase == .idle || state.phase == .loading
        // Refresh after an error shows Loading again; a refresh of a shown list keeps it.
        if fromNothing || (!quiet && state.phase != .loaded) { state.phase = .loading }
        return .run { [networksClient] send in
            await send(.listResponse(machine: machine, Result { try await networksClient.list(machine) }.mapError(DeskError.wrap)))
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    private func showToast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        return .run { [clock] send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastExpired)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
