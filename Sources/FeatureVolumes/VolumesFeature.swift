import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import Foundation

/// The Sort menu of the Volumes page (parity V5): names A to Z first, sizes and dates biggest or newest first.
public enum VolumeSort: String, CaseIterable, Equatable, Sendable {
    case name, size, created

    public var title: String {
        switch self {
        case .name: "Name"
        case .size: "Size"
        case .created: "Created"
        }
    }

    /// The direction a field starts in the first time it is picked.
    public var startsAscending: Bool { self == .name }
}

/// The Volumes page: the volumes of the selected machine, a detail panel, the New Volume sheet, delete (blocked while in use) and Remove Unused.
@Reducer
public struct VolumesFeature: Sendable {
    public enum Status: Equatable, Sendable {
        case idle, loading, loaded
        case failed(DeskError)
    }

    /// The tabs of the volume detail pane (parity V4).
    public enum DetailTab: Int, CaseIterable, Equatable, Sendable {
        case info, files
        public var title: String { self == .info ? "Info" : "Files" }
        public var symbol: String { self == .info ? "info.circle" : "folder" }
        public var id: String { self == .info ? "info" : "files" }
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
        /// Whether the picked machine's Docker is on: anything but `.running` shows the engine-off state instead of the list (T12).
        @Shared(.engineState) public var engine: EngineState
        /// The first `dockerUnreachable` of a run of them while the engine still reads as running (the grace of `ResourcePhase.quietAfterStop`).
        public var unreachableSince: Date?
        /// T12: the page waits for Docker after a start (the starting state shows until the first answer).
        var dockerWait: DockerWait?
        /// The start the page saw (a start that ends running begins `dockerWait`).
        var startSeen: DockerWait?
        /// The machine whose volumes are shown.
        public var machine: String?
        public var status: Status
        /// The page has an answer of its own (a list or an error), shown even while the shell's engine state is unknown.
        public var hasAnswer: Bool { if case .failed = status { true } else { status == .loaded } }
        public var volumes: IdentifiedArrayOf<Volume>
        public var selection: Volume.ID?
        public var query: String
        public var sort: VolumeSort = .name
        public var ascending = true
        public var detailTab: DetailTab = .info
        /// The Files tab: the shared Files browser on a helper container that mounts the volume at /volume (removed when the tab closes).
        public var files: FilesFeature.State?
        public var helper: String?
        @Presents public var create: NewVolumeFeature.State?
        public var dialog: Dialog?
        public var toast: String?
        /// The Search field has the keyboard (the page's view binds its focus to this).
        public var searchFocused = false
        /// The fold of the unused volumes is open (owner's last notes T2): folded at first, kept in the app's settings suite.
        public var inactiveOpen = false
        /// A search shows its matches inside the fold.
        public var inactiveForced: Bool { !query.trimmingCharacters(in: .whitespaces).isEmpty }
        public var inactiveShown: Bool { InactiveFold.isShown(open: inactiveOpen, forced: inactiveForced || selectionInFold) }
        /// The selected volume is unused (a new one is): the fold shows it.
        public var selectionInFold: Bool { selected.map { $0.usedBy.isEmpty } ?? false }
        /// The rows on show: in use, then the unused ones while the fold shows them.
        public var shownRows: [Volume] { visible.filter { !$0.usedBy.isEmpty } + (inactiveShown ? visible.filter { $0.usedBy.isEmpty } : []) }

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

        /// The rows after the search field, in the Sort menu's order (the In Use and Unused sections keep it).
        public var visible: [Volume] {
            let q = query.trimmingCharacters(in: .whitespaces)
            let shown = q.isEmpty ? Array(volumes) : volumes.filter { $0.name.localizedCaseInsensitiveContains(q) }
            return Self.sorted(shown, by: sort, ascending: ascending)
        }

        static func sorted(_ list: [Volume], by field: VolumeSort, ascending: Bool) -> [Volume] {
            let ordered = list.sorted { a, b in
                switch field {
                case .name: return byName(a, b)
                case .size: return (a.sizeBytes ?? -1, b.name) < (b.sizeBytes ?? -1, a.name)
                case .created: return (a.created, b.name) < (b.created, a.name)
                }
            }
            return ascending ? ordered : ordered.reversed()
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
        case queryChanged(String)
        /// The Unused header: shows or folds the unused volumes (kept per page).
        case inactiveFoldToggled
        case clearQueryTapped
        /// A field of the Sort menu: a new field starts in its own direction; the same field again turns the direction round.
        case sortTapped(VolumeSort)
        case rowTapped(Volume.ID)
        case closeDetailTapped
        case detailTabSelected(DetailTab)
        /// The Files tab's helper container is ready (for this volume).
        case helperOpened(volume: String, id: String)
        case helperFailed(DeskError)
        case files(FilesFeature.Action)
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

    enum CancelID { case load, toast, observe, events, eventsReload, dockerWait }

    /// Docker's answers that mean the machine is not running: quiet, never an error screen while the machine stops.
    static let quietCodes: Set<DeskError.Code> = [.dockerUnreachable, .machineNotRunning, .machineNotFound]

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)

    @Dependency(\.volumesClient) var volumes
    @Dependency(\.containersClient) var containers
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date.now) var now
    @Dependency(\.defaultAppStorage) var settings

    /// The app setting that keeps the fold of the unused volumes open.
    public static let inactiveOpenKey = "volumesInactiveOpen"

    public init() {}

    private func load(_ machine: String) -> Effect<Action> {
        .run { send in
            do { await send(.loaded(try await volumes.list(machine))) }
            catch { await send(.loadFailed(.wrap(error))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    /// Closes the Files tab: removes its helper container.
    private func closeFiles(_ state: inout State) -> Effect<Action> {
        state.files = nil
        guard let id = state.helper, let machine = state.machine else { state.helper = nil; return .none }
        state.helper = nil
        return .run { [volumes] _ in await volumes.closeHelper(machine, id) }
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
                state.inactiveOpen = settings.bool(forKey: Self.inactiveOpenKey)
                _ = DockerWait.follow(state.engine, seen: &state.startSeen, now: now)
                // Coming back to the page keeps the list on screen and refreshes it quietly.
                let watch: Effect<Action> = .publisher { state.$selectedMachine.publisher.dropFirst().removeDuplicates().map(Action.machineChanged) }
                    .cancellable(id: CancelID.observe, cancelInFlight: true)
                guard let name = state.selectedMachine else {
                    state.machine = nil
                    state.volumes = []
                    state.selection = nil
                    // The shell could not read the machines: its error shows as the page's (never blank).
                    state.status = EngineUnavailable.error(state.engine).map(Status.failed) ?? .idle
                    return .merge(.cancel(id: CancelID.load), watch)
                }
                // A machine known to be off is not asked: the engine-off state speaks (no Loading, no "No machine" in between).
                guard !state.engine.isKnownOff else { return watch }
                let failed = { if case .failed = state.status { return true }; return false }()
                if state.machine != name || (state.status != .loaded && !failed) {
                    state.machine = name
                    state.status = .loading
                }
                return .merge(load(name), watch)

            case .engineChanged:
                if let wait = DockerWait.follow(state.engine, seen: &state.startSeen, now: now) {
                    state.dockerWait = wait
                } else if let wait = state.dockerWait, !wait.holds(state.engine) {
                    state.dockerWait = nil
                }
                if state.selectedMachine == nil, let error = EngineUnavailable.error(state.engine) {
                    state.status = .failed(error)
                    return .none
                }
                guard state.engine.isRunning || EngineUnavailable.error(state.engine) != nil else {
                    if state.status == .loading { state.status = .idle }
                    return .cancel(id: CancelID.load)
                }
                guard let name = state.selectedMachine else { return .none }
                if state.machine != name || state.status == .idle || state.status == .loading {
                    state.machine = name
                    state.status = .loading
                }
                return load(name)

            case .dockerWaitRetryDue:
                guard let wait = state.dockerWait, wait.holds(state.engine), state.machine == wait.machine else { return .none }
                return load(wait.machine)

            case let .engineOff(tap):
                return EngineOffEffect.run(tap, engine: state.engine, page: .volumes)

            case let .machinesChecked(error):
                guard let error, EngineUnavailable.error(state.engine) != nil, state.selectedMachine == nil else { return .none }
                state.volumes = []
                state.status = .failed(error)
                return .none

            case let .machineChanged(name):
                guard name != state.machine else { return .none }
                let closing = closeFiles(&state)
                state.detailTab = .info
                state.machine = name
                state.dockerWait = nil
                state.selection = nil
                state.create = nil
                state.dialog = nil
                state.volumes = []
                guard let name else {
                    state.status = .idle
                    return .merge(closing, .cancel(id: CancelID.load))
                }
                guard !state.engine.isKnownOff else {
                    state.status = .idle
                    return .merge(closing, .cancel(id: CancelID.load))
                }
                state.status = .loading
                return .merge(closing, load(name))

            case let .loaded(list):
                state.unreachableSince = nil
                state.dockerWait = nil
                state.volumes = IdentifiedArray(uniqueElements: list.sorted(by: State.byName))
                state.status = .loaded
                if let id = state.selection, state.volumes[id: id] == nil { state.selection = nil }
                return .none

            case let .loadFailed(error):
                if Self.quietCodes.contains(error.code) {
                    // The machine stopped (or is stopping): not an error. The engine-off state speaks once the shell sees the stop; within
                    // `ResourcePhase.quietAfterStop` of the first refusal what is shown stays (no error screen in between, T12).
                    if state.status == .loading { state.status = .idle }
                    guard !state.engine.isKnownOff else { state.dockerWait = nil; return .none }
                    if let machine = state.machine, state.engine.isRunning, state.dockerWait != nil || (state.volumes.isEmpty && state.status != .loaded) {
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
                    } else {
                        let since = state.unreachableSince ?? now
                        state.unreachableSince = since
                        guard now.timeIntervalSince(since) >= ResourcePhase<[Volume]>.quietAfterStop else { return .none }
                    }
                }
                state.dockerWait = nil
                state.unreachableSince = nil
                state.status = .failed(error)
                return .none

            case .eventsStarted:
                guard let machine = state.selectedMachine else { return .cancel(id: CancelID.events) }
                return .run { [containers, clock] send in
                    // Reconnect after the stream ends or fails, until the page is hidden. The stream ending means the engine went away
                    // (the machine stopped, Docker restarted): reload at once, and again before each reconnect.
                    try await EngineEventsWatch.follow(machine, containers: containers, clock: clock,
                                                       event: { await send(.eventReceived) }, reload: { await send(.eventsReloadDue) })
                }
                .cancellable(id: CancelID.events, cancelInFlight: true)

            case .eventsStopped:
                state.detailTab = .info
                return .merge(.cancel(id: CancelID.events), .cancel(id: CancelID.eventsReload), closeFiles(&state))

            case .eventReceived:
                // Coalesce: a burst of events reloads once, after a quiet moment.
                return .run { [clock] send in
                    try await clock.sleep(for: Self.eventsCoalesce)
                    await send(.eventsReloadDue)
                }
                .cancellable(id: CancelID.eventsReload, cancelInFlight: true)

            case .eventsReloadDue:
                guard let machine = state.machine, state.status != .idle, state.status != .loading, !state.engine.isKnownOff else { return .none }
                return load(machine)

            case .retryTapped:
                guard let machine = state.machine else {
                    return EngineUnavailable.error(state.engine) != nil && state.selectedMachine == nil ? EngineUnavailable.retry(Action.machinesChecked) : .none
                }
                state.status = .loading
                return load(machine)

            case let .queryChanged(text):
                state.query = text
                return .none

            case .clearQueryTapped:
                state.query = ""
                return .none

            case let .sortTapped(field):
                if state.sort == field { state.ascending.toggle() } else { state.sort = field; state.ascending = field.startsAscending }
                return .none

            case let .rowTapped(id):
                guard state.selection != id else { return .none }
                state.selection = id
                state.detailTab = .info
                return closeFiles(&state)

            case .inactiveFoldToggled:
                guard !state.inactiveForced else { return .none }
                state.inactiveOpen = !state.inactiveShown
                settings.set(state.inactiveOpen, forKey: Self.inactiveOpenKey)
                // Folding hides the selected volume: the detail closes (no ghost selection).
                if !state.inactiveOpen, state.selectionInFold { return .send(.closeDetailTapped) }
                return .none

            case .closeDetailTapped:
                state.selection = nil
                state.detailTab = .info
                return closeFiles(&state)

            case let .detailTabSelected(tab):
                state.detailTab = tab
                guard tab == .files, let volume = state.selection, let machine = state.machine else { return closeFiles(&state) }
                guard state.files == nil else { return .none }
                return .run { [volumes] send in
                    do { await send(.helperOpened(volume: volume, id: try await volumes.openHelper(machine, volume))) }
                    catch { await send(.helperFailed(.wrap(error))) }
                }

            case let .helperOpened(volume, id):
                guard state.detailTab == .files, state.selection == volume, state.helper == nil, let machine = state.machine else {
                    guard let machine = state.machine else { return .none }
                    return .run { [volumes] _ in await volumes.closeHelper(machine, id) }
                }
                state.helper = id
                state.files = FilesFeature.State(machine: machine, containerID: id, name: volume, path: "/volume", root: "/volume")
                return .none

            case let .helperFailed(error):
                state.detailTab = .info
                return show("Cannot open the files: \(error.message)", &state)

            case .files:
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

            case let .create(.presented(.delegate(.imported(volume, file)))):
                state.create = nil
                state.volumes.remove(id: volume.id)
                state.volumes.append(volume)
                state.volumes.sort(by: State.byName)
                state.selection = volume.id
                state.query = ""
                return show("Imported \(file) into \(volume.name)", &state)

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
                case VolumesCommands.refresh: return .send(.retryTapped)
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
        .ifLet(\.files, action: \.files) { FilesFeature() }
    }
}
