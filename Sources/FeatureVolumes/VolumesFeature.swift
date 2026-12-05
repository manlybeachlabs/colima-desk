import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Volumes page: the volumes of the selected machine, a detail panel, the New Volume sheet, delete (blocked while in use) and Remove Unused.
@Reducer
public struct VolumesFeature: Sendable {
    public enum Status: Equatable, Sendable {
        case idle, loading, loaded
        /// No machine is selected, or the selected one is not running (volumes-S19 shares the empty state with Images and Networks).
        case noMachine
        case failed(DeskError)
    }

    /// The dialog over the page, at most one.
    public enum Dialog: Equatable, Sendable {
        case confirmDelete(String)
        /// The volume is used: its name and the containers that use it.
        case blocked(String, users: [String])
        case confirmPrune(count: Int, bytes: Int64)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        @Shared(.selectedMachine) public var selectedMachine: String?
        /// The machine whose volumes are shown.
        public var machine: String?
        public var status: Status
        public var volumes: IdentifiedArrayOf<Volume>
        public var selection: Volume.ID?
        public var query: String
        @Presents public var create: NewVolumeFeature.State?
        public var dialog: Dialog?
        public var toast: String?
        /// The Search field has the keyboard (the page's view binds its focus to this).
        public var searchFocused = false

        public init(machine: String? = nil, status: Status = .idle, volumes: [Volume] = [], selection: Volume.ID? = nil, query: String = "",
                    create: NewVolumeFeature.State? = nil, dialog: Dialog? = nil, toast: String? = nil) {
            self.machine = machine
            self.status = status
            self.volumes = IdentifiedArray(uniqueElements: volumes.sorted(by: Self.byName))
            self.selection = selection
            self.query = query
            self.create = create
            self.dialog = dialog
            self.toast = toast
        }

        static func byName(_ a: Volume, _ b: Volume) -> Bool { a.name.localizedStandardCompare(b.name) == .orderedAscending }

        /// The rows after the search field.
        public var visible: [Volume] {
            let q = query.trimmingCharacters(in: .whitespaces)
            return q.isEmpty ? Array(volumes) : volumes.filter { $0.name.localizedCaseInsensitiveContains(q) }
        }
        public var selected: Volume? { selection.flatMap { volumes[id: $0] } }
        public var unused: [Volume] { volumes.filter { $0.usedBy.isEmpty } }
        public var unusedBytes: Int64 { unused.reduce(0) { $0 + ($1.sizeBytes ?? 0) } }
        public var totalBytes: Int64 { volumes.reduce(0) { $0 + ($1.sizeBytes ?? 0) } }

        /// "6 volumes · 1.9 GB"
        public var subtitle: String {
            switch status {
            case .idle, .loading: return "Loading"
            case .failed: return "Unavailable"
            case .noMachine: return "No machine"
            case .loaded:
                if volumes.isEmpty { return "No volumes" }
                return "\(volumes.count) \(volumes.count == 1 ? "volume" : "volumes") · \(PlainSize.disk(totalBytes))"
            }
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case machineChanged(String?)
        case loaded([Volume])
        case loadFailed(DeskError)
        case retryTapped
        /// The page shows No machine: look again (the machine may have started meanwhile).
        case recheckMachine
        /// The page is shown / hidden: follow the machine's Docker events while it shows (the same mechanism as the Containers page), so a machine
        /// that stops under an open page shows the stopped notice at once.
        case eventsStarted
        case eventsStopped
        case eventReceived
        case eventsReloadDue
        case queryChanged(String)
        case clearQueryTapped
        case rowTapped(Volume.ID)
        case closeDetailTapped
        case newVolumeTapped
        case create(PresentationAction<NewVolumeFeature.Action>)
        case deleteTapped(Volume.ID)
        case confirmDeleteTapped
        case deleted(String)
        case deleteFailed(DeskError)
        case pruneTapped
        case confirmPruneTapped
        case pruned(PruneResult)
        case pruneFailed(DeskError)
        case dialogDismissed
        case copyMountpointTapped
        case openMachinesTapped
        case setSearchFocused(Bool)
        /// A menu command of `VolumesCommands` (by id), forwarded by the app root.
        case menuCommand(String)
        case showContainerTapped(String)
        case toastCleared
    }

    enum CancelID { case load, toast, observe, recheck, events, eventsReload }

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)

    @Dependency(\.volumesClient) var volumes
    @Dependency(\.containersClient) var containers
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock

    public init() {}

    private func load(_ machine: String) -> Effect<Action> {
        .run { send in
            do { await send(.loaded(try await volumes.list(machine))) }
            catch { await send(.loadFailed(.wrap(error))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    private func show(_ text: String, _ state: inout State) -> Effect<Action> {
        state.toast = text
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastCleared)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                // Coming back to the page keeps the list on screen and refreshes it quietly.
                let watch: Effect<Action> = .publisher { state.$selectedMachine.publisher.dropFirst().removeDuplicates().map(Action.machineChanged) }
                    .cancellable(id: CancelID.observe, cancelInFlight: true)
                guard let name = state.selectedMachine else {
                    state.machine = nil
                    state.volumes = []
                    state.selection = nil
                    state.status = .noMachine
                    return .merge(.cancel(id: CancelID.load), watch)
                }
                if state.machine != name || state.status != .loaded {
                    state.machine = name
                    state.status = .loading
                }
                return .merge(load(name), watch)

            case let .machineChanged(name):
                guard name != state.machine else { return .none }
                state.machine = name
                state.selection = nil
                state.create = nil
                state.dialog = nil
                state.volumes = []
                guard let name else {
                    state.status = .noMachine
                    return .cancel(id: CancelID.load)
                }
                state.status = .loading
                // The events follow the machine the page shows.
                return .merge(load(name), .send(.eventsStarted))

            case let .loaded(list):
                state.volumes = IdentifiedArray(uniqueElements: list.sorted(by: State.byName))
                state.status = .loaded
                if let id = state.selection, state.volumes[id: id] == nil { state.selection = nil }
                return .none

            case let .loadFailed(error):
                if [.machineNotRunning, .machineNotFound].contains(error.code) {
                    state.volumes = []
                    state.selection = nil
                    state.status = .noMachine
                    // A page that says No machine looks again every few seconds, so a machine that starts under it shows its list.
                    return .run { [clock] send in
                        try await clock.sleep(for: .seconds(3))
                        await send(.recheckMachine)
                    }
                    .cancellable(id: CancelID.recheck, cancelInFlight: true)
                } else {
                    state.status = .failed(error)
                }
                return .none

            case .recheckMachine:
                guard state.status == .noMachine, let machine = state.machine else { return .none }
                return load(machine)

            case .eventsStarted:
                guard let machine = state.machine ?? state.selectedMachine else { return .none }
                return .run { [containers, clock] send in
                    // Reconnect after the stream ends or fails, until the page is hidden. The stream ending means the engine went away
                    // (the machine stopped, Docker restarted): reload at once, and again before each reconnect.
                    var reconnecting = false
                    while !Task.isCancelled {
                        if reconnecting { await send(.eventsReloadDue) }
                        reconnecting = true
                        do { for try await _ in containers.events(machine) { await send(.eventReceived) } } catch {}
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
                guard let machine = state.machine, state.status != .idle, state.status != .loading else { return .none }
                return load(machine)

            case .retryTapped:
                guard let machine = state.machine else { return .none }
                state.status = .loading
                return load(machine)

            case let .queryChanged(text):
                state.query = text
                return .none

            case .clearQueryTapped:
                state.query = ""
                return .none

            case let .rowTapped(id):
                state.selection = id
                return .none

            case .closeDetailTapped:
                state.selection = nil
                return .none

            case .newVolumeTapped:
                guard state.status == .loaded, let machine = state.machine else { return .none }
                state.create = NewVolumeFeature.State(machine: machine, existing: Set(state.volumes.map(\.name)))
                return .none

            case let .create(.presented(.delegate(.created(volume)))):
                state.create = nil
                state.volumes.append(volume)
                state.volumes.sort(by: State.byName)
                state.selection = volume.id
                state.query = ""
                return show("Created \(volume.name)", &state)

            case .create(.presented(.delegate(.cancelled))):
                state.create = nil
                return .none

            case .create:
                return .none

            case let .deleteTapped(id):
                guard let volume = state.volumes[id: id] else { return .none }
                state.dialog = volume.usedBy.isEmpty ? .confirmDelete(volume.name) : .blocked(volume.name, users: volume.usedBy)
                return .none

            case .confirmDeleteTapped:
                guard case let .confirmDelete(name) = state.dialog, let machine = state.machine else { return .none }
                state.dialog = nil
                return .run { send in
                    do {
                        try await volumes.remove(machine, name, false)
                        await send(.deleted(name))
                    } catch { await send(.deleteFailed(.wrap(error))) }
                }

            case let .deleted(name):
                state.volumes.remove(id: name)
                if state.selection == name { state.selection = nil }
                return show("Deleted \(name)", &state)

            case let .deleteFailed(error):
                return show(error.message, &state)

            case .pruneTapped:
                let unused = state.unused
                guard !unused.isEmpty else { return .none }
                state.dialog = .confirmPrune(count: unused.count, bytes: state.unusedBytes)
                return .none

            case .confirmPruneTapped:
                guard case .confirmPrune = state.dialog, let machine = state.machine else { return .none }
                state.dialog = nil
                return .run { send in
                    do { await send(.pruned(try await volumes.prune(machine))) }
                    catch { await send(.pruneFailed(.wrap(error))) }
                }

            case let .pruned(result):
                let gone = Set(result.deleted)
                state.volumes.removeAll { gone.contains($0.name) }
                if let id = state.selection, state.volumes[id: id] == nil { state.selection = nil }
                let count = result.deleted.count
                let text = count == 0 ? "Nothing to remove" : "Removed \(count) \(count == 1 ? "volume" : "volumes") · freed \(PlainSize.disk(result.reclaimedBytes))"
                return show(text, &state)

            case let .pruneFailed(error):
                return show(error.message, &state)

            case .dialogDismissed:
                state.dialog = nil
                return .none

            case .copyMountpointTapped:
                guard let mountpoint = state.selected?.mountpoint else { return .none }
                return .merge(.run { [hostClient] _ in await hostClient.copy(mountpoint) }, show("Mountpoint copied", &state))

            case .openMachinesTapped:
                return .run { _ in navigator.open(NavigationRequest(page: .machines)) }

            case let .setSearchFocused(on):
                state.searchFocused = on
                return .none

            case let .menuCommand(id):
                switch id {
                case VolumesCommands.new: return .send(.newVolumeTapped)
                case VolumesCommands.prune: return .send(.pruneTapped)
                case VolumesCommands.copyMountpoint: return state.selection == nil ? .none : .send(.copyMountpointTapped)
                case VolumesCommands.delete: return state.selection.map { .send(.deleteTapped($0)) } ?? .none
                default: return .none
                }

            case let .showContainerTapped(name):
                state.dialog = nil
                guard let machine = state.machine else { return .none }
                return .run { _ in
                    // The Containers page selects by id; the volume lists names.
                    let id = (try? await containers.list(machine))?.first { $0.name == name }?.id ?? name
                    navigator.open(NavigationRequest(page: .containers, selection: id))
                }

            case .toastCleared:
                state.toast = nil
                return .none
            }
        }
        .ifLet(\.$create, action: \.create) { NewVolumeFeature() }
    }
}
