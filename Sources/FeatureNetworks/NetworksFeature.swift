import ComposableArchitecture
import DeskKit
import Foundation

/// The Networks page: the networks of the selected machine, an inspect panel, create, delete and prune.
@Reducer
public struct NetworksFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case idle
            case loading
            case loaded
            /// No machine is selected, or the selected one is not running.
            case noMachine
            case failed(DeskError)
        }

        @Shared(.selectedMachine) public var machine: String?
        public var phase: Phase = .idle
        public var networks: [Network] = []
        /// The machine `networks` was loaded for.
        public var loadedMachine: String?
        public var selection: Network.ID?
        public var filter = ""
        public var confirmingDelete: Network.ID?
        /// A network with containers cannot be deleted: the dialog names them (the same dialog as a volume in use).
        public var blockedDelete: Network.ID?
        public var confirmingPrune = false
        public var isWorking = false
        /// A refused delete or prune, shown as a notice above the list.
        public var notice: DeskError?
        public var toast: String?
        @Presents public var create: CreateNetworkFeature.State?

        public init(phase: Phase = .idle, networks: [Network] = [], loadedMachine: String? = nil, selection: Network.ID? = nil, filter: String = "") {
            self.phase = phase
            self.networks = networks
            self.loadedMachine = loadedMachine
            self.selection = selection
            self.filter = filter
        }

        public var visibleNetworks: [Network] {
            let text = filter.trimmingCharacters(in: .whitespaces).lowercased()
            guard !text.isEmpty else { return networks }
            return networks.filter { [$0.name, $0.driver, $0.subnet ?? ""].contains { $0.lowercased().contains(text) } }
        }

        public var selected: Network? { selection.flatMap { id in networks.first { $0.id == id } } }
        public var blocked: Network? { blockedDelete.flatMap { id in networks.first { $0.id == id } } }
        public var deleting: Network? { confirmingDelete.flatMap { id in networks.first { $0.id == id } } }
        /// Networks a prune would remove.
        public var unused: [Network] { networks.filter { !$0.isBuiltIn && $0.containers.isEmpty } }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case machineChanged
        case refreshTapped
        /// The page shows No machine: look again (the machine may have started meanwhile).
        case recheckMachine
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

    private enum CancelID { case toast, load, recheck, events, eventsReload }

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)

    @Dependency(\.networksClient) var networksClient
    @Dependency(\.containersClient) var containersClient
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                // Coming back keeps the list (or the error of the same machine) on screen and refreshes it quietly (the machine may have stopped,
                // or started, meanwhile).
                return load(&state, keepShown: true)
            case .machineChanged:
                guard state.loadedMachine != state.machine else { return .none }
                state.selection = nil
                state.filter = ""
                state.notice = nil
                return load(&state)
            case .refreshTapped:
                return load(&state)
            case let .listResponse(machine, result):
                guard machine == state.machine else { return .none }
                switch result {
                case let .success(networks):
                    state.networks = networks
                    state.loadedMachine = machine
                    state.phase = .loaded
                    if let selection = state.selection, !networks.contains(where: { $0.id == selection }) { state.selection = nil }
                case let .failure(error):
                    state.networks = []
                    state.loadedMachine = machine
                    state.phase = [.machineNotRunning, .machineNotFound].contains(error.code) ? .noMachine : .failed(error)
                    if state.phase == .noMachine {
                        // A page that says No machine looks again every few seconds, so a machine that starts under it shows its list.
                        return .run { [clock] send in
                            try await clock.sleep(for: .seconds(3))
                            await send(.recheckMachine)
                        }
                        .cancellable(id: CancelID.recheck, cancelInFlight: true)
                    }
                }
                return .none
            case .recheckMachine:
                guard state.phase == .noMachine, let machine = state.machine else { return .none }
                return .run { [networksClient] send in
                    await send(.listResponse(machine: machine, Result { try await networksClient.list(machine) }.mapError(DeskError.wrap)))
                }
                .cancellable(id: CancelID.load, cancelInFlight: true)
            case .eventsStarted:
                guard let machine = state.machine else { return .cancel(id: CancelID.events) }
                return .run { [containersClient, clock] send in
                    // Reconnect after the stream ends or fails, until the page is hidden. The stream ending means the engine went away
                    // (the machine stopped, Docker restarted): reload at once, and again before each reconnect.
                    var reconnecting = false
                    while !Task.isCancelled {
                        if reconnecting { await send(.eventsReloadDue) }
                        reconnecting = true
                        do { for try await _ in containersClient.events(machine) { await send(.eventReceived) } } catch {}
                        if Task.isCancelled { break }
                        await send(.eventsReloadDue)
                        try await clock.sleep(for: .seconds(5))
                    }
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
                return load(&state)
            case let .select(id):
                state.selection = state.selection == id ? nil : id
                return .none
            case .closeDetail:
                state.selection = nil
                return .none
            case let .filterChanged(text):
                state.filter = text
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

    private func load(_ state: inout State, keepShown: Bool = false) -> Effect<Action> {
        guard let machine = state.machine else {
            state.phase = .noMachine
            state.networks = []
            state.loadedMachine = nil
            return .cancel(id: CancelID.load)
        }
        let failed = { if case .failed = state.phase { return true }; return false }()
        if state.loadedMachine != machine || (state.phase != .loaded && !(keepShown && failed)) { state.phase = .loading }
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
