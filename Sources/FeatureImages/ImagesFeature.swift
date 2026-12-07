import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import DeskTerminal
import Foundation

/// Opens the Terminal tab of an image: starts a temporary container of it, then a shell in that container. The reducer takes both from its
/// dependencies and keeps them in state for the view's terminal pane. Always equal to another, so it never makes state compare unequal.
public struct ImageTerminalOpener: Equatable, Sendable {
    public var start: @Sendable (_ machine: String, _ reference: String) async throws -> String
    public var exec: @Sendable (_ machine: String, _ id: String, _ size: TerminalSize) async throws -> any TerminalSession
    public init(start: @escaping @Sendable (String, String) async throws -> String, exec: @escaping @Sendable (String, String, TerminalSize) async throws -> any TerminalSession) {
        self.start = start
        self.exec = exec
    }
    public static func == (lhs: Self, rhs: Self) -> Bool { true }
}

/// The Images page: the images of the selected machine; search, sort, delete, prune and pull.
@Reducer
public struct ImagesFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case idle
            case loading
            case loaded
            case failed(DeskError)
        }

        /// A container that uses the selected image.
        public struct User: Equatable, Sendable, Identifiable {
            public var id: String
            public var name: String

            public init(id: String, name: String) {
                self.id = id
                self.name = name
            }
        }

        /// A dialog over the page.
        public enum Dialog: Equatable, Sendable {
            case delete(ImageRow)
            case blocked(ImageRow)
            case prune
        }

        public struct PruneNote: Equatable, Sendable {
            public var reclaimedBytes: Int64
            public var removed: Int

            public init(reclaimedBytes: Int64, removed: Int) {
                self.reclaimedBytes = reclaimedBytes
                self.removed = removed
            }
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
        /// The page has an answer of its own (a list or an error), shown even while the shell's engine state is unknown.
        public var hasAnswer: Bool { if case .failed = phase { true } else { phase == .loaded } }
        public var images: [ContainerImage] = []
        public var loadedMachine: String?
        public var search = ""
        /// The machine's own architecture: an image of another one carries a badge on its row (parity I3).
        public var nativeArch = ImageArch.native
        public var sort: SortField = .repository
        public var ascending = true
        public var selection: String?
        public var now = Date(timeIntervalSince1970: 0)
        public var dialog: Dialog?
        public var pruneAlsoTagged = false
        public var isWorking = false
        public var toast: String?
        /// The containers that use the selected row's image (loaded when a row is selected).
        public var users: [User] = []
        /// The Search field has the keyboard (the page's view binds its focus to this).
        public var searchFocused = false
        /// The fold of the unused images is open (owner's last notes T2): folded at first, kept in the app's settings suite.
        public var inactiveOpen = false
        /// A search shows its matches inside the fold.
        public var inactiveForced: Bool { isFiltering }
        public var inactiveShown: Bool { InactiveFold.isShown(open: inactiveOpen, forced: inactiveForced || selectionInFold) }
        /// The selected image is unused (a new pull is): the fold shows it.
        public var selectionInFold: Bool { selectedRow.map { $0.image.containers == 0 } ?? false }
        public var pruneNote: PruneNote?
        @Presents public var pull: PullFeature.State?
        /// The tab of the detail pane (parity I4: Info and Terminal).
        public var detailTab: DetailTab = .info
        /// The temporary container of the Terminal tab, removed when the tab closes.
        public var scratch: String?
        public var terminalOpener: ImageTerminalOpener?
        /// The Files tab: the shared Files browser on a created (never started) container of the image, removed when the tab closes.
        public var files: FilesFeature.State?
        /// The Import Image sheet (parity I1).
        @Presents public var importing: ImportFeature.State?

        public init() {}

        public var isFiltering: Bool { !search.trimmingCharacters(in: .whitespaces).isEmpty }

        /// Rows after the search and the sort.
        public var rows: [ImageRow] {
            let all = ImageRow.rows(for: images)
            let q = search.trimmingCharacters(in: .whitespaces).lowercased()
            let filtered = q.isEmpty ? all : all.filter { row in
                row.repository.lowercased().contains(q) || row.tag.lowercased().contains(q) || row.image.id.lowercased().contains(q)
            }
            return Self.sorted(filtered, by: sort, ascending: ascending)
        }

        public var selectedRow: ImageRow? { rows.first { $0.id == selection } }
        public var totalBytes: Int64 { images.reduce(0) { $0 + $1.sizeBytes } }

        public var subtitle: String {
            switch phase {
            case .idle, .loading: return "Loading"
            case .failed: return "Unavailable"
            case .loaded:
                if isFiltering { return "\(rows.count) of \(ImagesFormat.count(images.count, "image"))" }
                return images.isEmpty ? "No images" : "\(ImagesFormat.count(images.count, "image")) · \(PlainSize.disk(totalBytes))"
            }
        }

        /// Images prune would remove: dangling ones, or every unused one when `all`.
        public func prunable(all: Bool) -> [ContainerImage] {
            images.filter { all ? $0.containers == 0 : $0.isDangling }
        }

        static func sorted(_ rows: [ImageRow], by field: SortField, ascending: Bool) -> [ImageRow] {
            func compare<T: Comparable>(_ a: T, _ b: T) -> Int { a == b ? 0 : (a < b ? -1 : 1) }
            let ordered = rows.sorted { a, b in
                var result: Int
                switch field {
                case .repository:
                    let c = a.repository.localizedStandardCompare(b.repository)
                    result = c == .orderedSame ? compare(a.tag.lowercased(), b.tag.lowercased()) : (c == .orderedAscending ? -1 : 1)
                case .size: result = compare(a.image.sizeBytes, b.image.sizeBytes)
                case .created: result = compare(a.image.created, b.image.created)
                case .inUse: result = compare(a.image.containers, b.image.containers)
                }
                if result == 0 { result = compare(a.id, b.id) }
                return result < 0
            }
            return ascending ? ordered : Array(ordered.reversed())
        }
    }

    /// The tabs of the image detail pane.
    public enum DetailTab: Int, CaseIterable, Equatable, Sendable {
        case info, terminal, files
        public var title: String { ["Info", "Terminal", "Files"][rawValue] }
        public var symbol: String { ["info.circle", "terminal", "folder"][rawValue] }
        public var id: String { ["info", "terminal", "files"][rawValue] }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case machineChanged(String?)
        case detailTabSelected(DetailTab)
        /// The Terminal tab's temporary container started (for the row it was opened on).
        case scratchStarted(String, String)
        /// The Files tab's container is created (for the row it was opened on).
        case filesContainerCreated(String, String)
        case filesContainerFailed(DeskError)
        case files(FilesFeature.Action)
        case refreshTapped
        /// The shell's engine state changed (the view follows `engine`): a machine that starts under the page loads its list quietly.
        case engineChanged
        /// T12: ask Docker again while the page waits for it after a start.
        case dockerWaitRetryDue
        /// A button of the engine-off state.
        case engineOff(EngineOffTap)
        /// Try Again's machines read while the shell could not read them (`EngineUnavailable`): its error, or nil.
        case machinesChecked(DeskError?)
        /// "Run…" on an image row or in its detail: the New Container sheet on the Containers page, with this image (T11).
        case runTapped(String)
        /// The page is shown / hidden: follow the machine's Docker events while it shows (the same mechanism as the Containers page), so a machine
        /// that stops under an open page shows the stopped notice at once.
        case eventsStarted
        case eventsStopped
        case eventReceived
        case eventsReloadDue
        case loaded(machine: String, TaskResult<[ContainerImage]>)
        case searchChanged(String)
        /// The Unused header: shows or folds the images no container uses (kept per page).
        case inactiveFoldToggled
        case clearSearchTapped
        case sortTapped(SortField)
        case rowTapped(String)
        case escapePressed
        case deleteTapped(String)
        case deleteSelectedTapped
        case deleteConfirmed
        case deleteResponse(ImageRow, DeskError?)
        case blockedShowContainersTapped
        case dialogDismissed
        case pruneTapped
        case pruneAlsoTaggedChanged(Bool)
        case pruneConfirmed
        case pruneResponse(TaskResult<PruneResult>)
        case dismissPruneNote
        case toastCleared
        case pullTapped
        case pull(PresentationAction<PullFeature.Action>)
        /// Import in the toolbar (parity I1): asks for a `docker save` archive, then loads it in the Import Image sheet.
        case importTapped
        case importFileChosen(URL?)
        case importing(PresentationAction<ImportFeature.Action>)
        case usersLoaded(String, [State.User])
        case openMachinesTapped
        case showUserTapped(String)
        case setSearchFocused(Bool)
        /// A menu command of `ImagesCommands` (by id), forwarded by the app root.
        case menuCommand(String)
    }

    enum CancelID { case machine, toast, events, eventsReload, load, dockerWait }

    /// Docker's answers that mean the machine is not running: quiet, never an error screen while the machine stops.
    static let quietCodes: Set<DeskError.Code> = [.dockerUnreachable, .machineNotRunning, .machineNotFound]

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)

    @Dependency(\.imagesClient) var images
    @Dependency(\.containersClient) var containers
    @Dependency(\.navigator) var navigator
    @Dependency(\.importFileClient) var importFile
    @Dependency(\.execClient) var exec
    @Dependency(\.date.now) var now
    @Dependency(\.continuousClock) var clock
    @Dependency(\.defaultAppStorage) var settings

    /// The app setting that keeps the fold of the unused images open.
    public static let inactiveOpenKey = "imagesInactiveOpen"

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.inactiveOpen = settings.bool(forKey: Self.inactiveOpenKey)
                _ = DockerWait.follow(state.engine, seen: &state.startSeen, now: now)
                // Coming back to the page keeps the list on screen and refreshes it quietly (the machine may have stopped, or started, meanwhile);
                // a page that showed no machine or an error tries again. An error of the same machine stays on screen while it tries (no loading flash).
                let quiet = state.phase == .loaded || { if case .failed = state.phase { return true }; return false }()
                let watch: Effect<Action> = .publisher {
                    state.$machine.publisher.dropFirst().removeDuplicates().map(Action.machineChanged)
                }
                .cancellable(id: CancelID.machine, cancelInFlight: true)
                // A machine known to be off is not asked: the engine-off state speaks (no Loading, no "No machine" in between).
                guard !state.engine.isKnownOff else { return watch }
                let load: Effect<Action> = if let machine = state.machine, state.loadedMachine == machine, quiet { Self.fetch(machine) } else { Self.load(&state) }
                return .merge(load, watch)

            case .engineChanged:
                if let wait = DockerWait.follow(state.engine, seen: &state.startSeen, now: now) {
                    state.dockerWait = wait
                } else if let wait = state.dockerWait, !wait.holds(state.engine) {
                    state.dockerWait = nil
                }
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return Self.load(&state) }
                guard state.engine.isRunning || EngineUnavailable.error(state.engine) != nil else {
                    if state.phase == .loading { state.phase = .idle }
                    return .cancel(id: CancelID.load)
                }
                if let machine = state.machine, state.loadedMachine == machine, state.phase != .idle, state.phase != .loading { return Self.fetch(machine) }
                return Self.load(&state)

            case .dockerWaitRetryDue:
                guard let wait = state.dockerWait, wait.holds(state.engine), state.machine == wait.machine else { return .none }
                return Self.fetch(wait.machine)

            case let .engineOff(tap):
                return EngineOffEffect.run(tap, engine: state.engine, page: .images)

            case let .machinesChecked(error):
                guard let error, EngineUnavailable.error(state.engine) != nil, state.machine == nil else { return .none }
                state.images = []
                state.phase = .failed(error)
                return .none

            case let .runTapped(reference):
                return .run { [navigator] _ in navigator.open(NavigationRequest(page: .containers, selection: "new?image=\(reference)")) }

            case let .machineChanged(name):
                guard name != state.loadedMachine else { return .none }
                state.dockerWait = nil
                state.selection = nil
                state.users = []
                state.dialog = nil
                state.pruneNote = nil
                state.pull = nil
                // The publisher fires before the shared value is stored: load the machine it names, not what `state.machine` still reads.
                return Self.load(&state, machine: name)

            case .refreshTapped:
                if state.machine == nil, EngineUnavailable.error(state.engine) != nil { return EngineUnavailable.retry(Action.machinesChecked) }
                // A shown list stays while it reads again; an error or nothing shows Loading.
                if let machine = state.machine, state.loadedMachine == machine, state.phase == .loaded, !state.engine.isKnownOff { return Self.fetch(machine) }
                return Self.load(&state)

            case let .loaded(machine, result):
                guard machine == state.machine else { return .none }
                state.now = now
                switch result {
                case let .success(list):
                    state.unreachableSince = nil
                    state.dockerWait = nil
                    state.images = list
                    state.phase = .loaded
                    if let s = state.selection, !state.rows.contains(where: { $0.id == s }) { state.selection = nil }
                    return Self.loadUsers(&state)
                case let .failure(error):
                    let wrapped = DeskError.wrap(error)
                    if Self.quietCodes.contains(wrapped.code) {
                        // The machine stopped (or is stopping): not an error. The engine-off state speaks once the shell sees the stop; within
                        // `ResourcePhase.quietAfterStop` of the first refusal what is shown stays (no error screen in between, T12).
                        if state.phase == .loading { state.phase = .idle }
                        guard !state.engine.isKnownOff else { state.dockerWait = nil; return .none }
                        if state.engine.isRunning, state.dockerWait != nil || (state.images.isEmpty && state.phase != .loaded) {
                            // T12: Colima says running and Docker does not answer yet (no list on screen): the starting state stays and the
                            // page asks again, up to `DockerWait.patience`.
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
                            guard now.timeIntervalSince(since) >= ResourcePhase<[ContainerImage]>.quietAfterStop else { return .none }
                        }
                    }
                    state.dockerWait = nil
                    state.unreachableSince = nil
                    state.images = []
                    state.phase = .failed(wrapped)
                }
                return .none

            case .eventsStarted:
                guard let machine = state.machine else { return .cancel(id: CancelID.events) }
                return Self.watchEvents(machine, containers: containers, clock: clock)

            case .eventsStopped:
                state.detailTab = .info
                return .merge(.cancel(id: CancelID.events), .cancel(id: CancelID.eventsReload), Self.closeScratch(&state))

            case let .detailTabSelected(tab):
                guard tab != state.detailTab else { return .none }
                state.detailTab = tab
                let closing = Self.closeScratch(&state)
                switch tab {
                case .info:
                    return closing
                case .terminal:
                    state.terminalOpener = ImageTerminalOpener(start: { [images] machine, reference in try await images.startScratch(machine, reference) },
                                                               exec: { [exec] machine, id, size in try await exec.container(machine, id, ["/bin/sh"], size) })
                    return closing
                case .files:
                    guard let row = state.selectedRow, let machine = state.machine else { return closing }
                    let (rowID, reference) = (row.id, row.reference ?? row.image.id)
                    return .merge(closing, .run { [images] send in
                        do { await send(.filesContainerCreated(rowID, try await images.createScratch(machine, reference))) }
                        catch { await send(.filesContainerFailed(.wrap(error))) }
                    })
                }

            case let .filesContainerCreated(rowID, id):
                guard state.detailTab == .files, state.selection == rowID, state.scratch == nil, let machine = state.machine else {
                    guard let machine = state.machine else { return .none }
                    return .run { [images] _ in await images.removeScratch(machine, id) }
                }
                state.scratch = id
                state.files = FilesFeature.State(machine: machine, containerID: id, name: state.selectedRow?.displayName, path: "/")
                return .none

            case let .filesContainerFailed(error):
                state.detailTab = .info
                return Self.toast(&state, "Cannot open the files: \(error.message)", clock: clock)

            case .files(.delegate(.openInTerminal)):
                // Open in Terminal (the Files tab's menus): the image's Terminal tab.
                return .send(.detailTabSelected(.terminal))

            case .files:
                return .none

            case let .scratchStarted(rowID, id):
                // A container that starts after its tab closed (or its row changed) goes at once.
                guard state.detailTab == .terminal, state.selection == rowID, let machine = state.machine else {
                    guard let machine = state.machine else { return .none }
                    return .run { [images] _ in await images.removeScratch(machine, id) }
                }
                let previous = Self.closeScratch(&state)
                state.scratch = id
                return previous

            case .eventReceived:
                // Coalesce: a burst of events reloads once, after a quiet moment.
                return .run { [clock] send in
                    try await clock.sleep(for: Self.eventsCoalesce)
                    await send(.eventsReloadDue)
                }
                .cancellable(id: CancelID.eventsReload, cancelInFlight: true)

            case .eventsReloadDue:
                guard let machine = state.machine, state.phase != .idle, state.phase != .loading, !state.engine.isKnownOff else { return .none }
                return Self.fetch(machine)

            case let .searchChanged(text):
                state.search = text
                return .none

            case .clearSearchTapped:
                state.search = ""
                return .none

            case let .sortTapped(field):
                if state.sort == field { state.ascending.toggle() } else { state.sort = field; state.ascending = field.startsAscending }
                return .none

            case let .rowTapped(id):
                state.selection = state.selection == id ? nil : id
                if state.selection != id || state.scratch != nil { state.detailTab = .info }
                return .merge(Self.closeScratch(&state), Self.loadUsers(&state))

            case let .usersLoaded(rowID, users):
                guard state.selection == rowID else { return .none }
                state.users = users
                return .none

            case let .showUserTapped(id):
                return .run { _ in navigator.open(NavigationRequest(page: .containers, selection: id)) }

            case .openMachinesTapped:
                return .run { _ in navigator.open(NavigationRequest(page: .machines)) }

            case let .setSearchFocused(on):
                state.searchFocused = on
                return .none

            case let .menuCommand(id):
                switch id {
                case ImagesCommands.pull: return .send(.pullTapped)
                case ImagesCommands.importImage: return .send(.importTapped)
                case ImagesCommands.prune: return .send(.pruneTapped)
                case ImagesCommands.delete: return .send(.deleteSelectedTapped)
                case ImagesCommands.refresh: return .send(.refreshTapped)
                case ImagesCommands.search:
                    state.searchFocused = true
                    return .none
                default: return .none
                }

            case .inactiveFoldToggled:
                guard !state.inactiveForced else { return .none }
                state.inactiveOpen = !state.inactiveShown
                settings.set(state.inactiveOpen, forKey: Self.inactiveOpenKey)
                // Folding hides the selected image: the detail closes (no ghost selection).
                if !state.inactiveOpen, state.selectionInFold, state.dialog == nil, state.pull == nil {
                    return .send(.escapePressed)
                }
                return .none

            case .escapePressed:
                if state.dialog != nil { state.dialog = nil } else if state.pull != nil, state.pull?.isPulling == false { state.pull = nil } else {
                    state.selection = nil
                    state.detailTab = .info
                    return Self.closeScratch(&state)
                }
                return .none

            case let .deleteTapped(id):
                guard let row = state.rows.first(where: { $0.id == id }) else { return .none }
                state.dialog = row.image.containers > 0 ? .blocked(row) : .delete(row)
                return .none

            case .deleteSelectedTapped:
                guard let id = state.selection else { return .none }
                return .send(.deleteTapped(id))

            case .deleteConfirmed:
                guard case let .delete(row) = state.dialog, let machine = state.machine else { return .none }
                state.dialog = nil
                state.isWorking = true
                return .run { send in
                    do {
                        // A tagged row goes by its reference (like `docker rmi redis:7`: the tag, and the image with its last tag); a dangling one by id.
                        try await images.remove(machine, row.reference ?? row.image.id, false)
                        await send(.deleteResponse(row, nil))
                    } catch {
                        await send(.deleteResponse(row, DeskError.wrap(error)))
                    }
                }

            case let .deleteResponse(row, error):
                state.isWorking = false
                if let error {
                    return Self.toast(&state, "Could not delete \(row.displayName): \(error.message)", clock: clock)
                }
                if let reference = row.reference, let index = state.images.firstIndex(where: { $0.id == row.image.id }), state.images[index].tags.count > 1 {
                    state.images[index].tags.removeAll { $0 == reference }
                } else {
                    state.images.removeAll { $0.id == row.image.id }
                }
                if let s = state.selection, !state.rows.contains(where: { $0.id == s }) { state.selection = nil }
                return Self.toast(&state, "Deleted \(row.displayName)", clock: clock)

            case .blockedShowContainersTapped:
                guard case let .blocked(row) = state.dialog, let machine = state.machine else { return .none }
                state.dialog = nil
                return .run { _ in
                    // Open the Containers page on the first container that blocks the delete.
                    let list = (try? await containers.list(machine)) ?? []
                    let first = list.first { row.image.tags.contains($0.image) }
                    navigator.open(NavigationRequest(page: .containers, selection: first?.id))
                }

            case .dialogDismissed:
                state.dialog = nil
                return .none

            case .pruneTapped:
                guard state.phase == .loaded, !state.prunable(all: true).isEmpty else {
                    return Self.toast(&state, "No unused images to prune", clock: clock)
                }
                state.pruneAlsoTagged = false
                state.dialog = .prune
                return .none

            case let .pruneAlsoTaggedChanged(on):
                state.pruneAlsoTagged = on
                return .none

            case .pruneConfirmed:
                guard state.dialog == .prune, let machine = state.machine else { return .none }
                let all = state.pruneAlsoTagged
                state.dialog = nil
                state.isWorking = true
                return .run { send in
                    await send(.pruneResponse(TaskResult { try await images.prune(machine, all) }))
                }

            case let .pruneResponse(result):
                state.isWorking = false
                switch result {
                case let .success(prune):
                    let gone = Set(prune.deleted)
                    state.images.removeAll { gone.contains($0.id) }
                    state.pruneNote = State.PruneNote(reclaimedBytes: prune.reclaimedBytes, removed: prune.deleted.count)
                    if let s = state.selection, !state.rows.contains(where: { $0.id == s }) { state.selection = nil }
                    return .none
                case let .failure(error):
                    return Self.toast(&state, "Could not prune: \(DeskError.wrap(error).message)", clock: clock)
                }

            case .dismissPruneNote:
                state.pruneNote = nil
                return .none

            case .toastCleared:
                state.toast = nil
                return .none

            case .pullTapped:
                guard let machine = state.machine, state.phase == .loaded else { return .none }
                state.pull = PullFeature.State(machine: machine)
                return .none

            case .pull(.presented(.delegate(.pulled))):
                // Reload quietly: the list stays on screen while the new image is fetched.
                guard let machine = state.machine else { return .none }
                return Self.fetch(machine)

            case .pull(.presented(.delegate(.close))):
                state.pull = nil
                return .none

            case .pull:
                return .none

            case .importTapped:
                guard state.machine != nil, state.phase == .loaded, state.importing == nil else { return .none }
                return .run { [importFile] send in
                    await send(.importFileChosen(await importFile.choose("Import Image", ["tar"])))
                }

            case let .importFileChosen(file):
                guard let file, let machine = state.machine else { return .none }
                state.importing = ImportFeature.State(machine: machine, file: file)
                return .send(.importing(.presented(.start)))

            case .importing(.presented(.delegate(.loaded))):
                // Reload quietly: the list stays on screen while the new image is fetched.
                guard let machine = state.machine else { return .none }
                return Self.fetch(machine)

            case .importing(.presented(.delegate(.close))):
                state.importing = nil
                return .none

            case .importing(.presented(.delegate(.chooseAnother))):
                state.importing = nil
                return .send(.importTapped)

            case .importing:
                return .none
            }
        }
        .ifLet(\.$pull, action: \.pull) { PullFeature() }
        .ifLet(\.$importing, action: \.importing) { ImportFeature() }
        .ifLet(\.files, action: \.files) { FilesFeature() }
    }

    static func load(_ state: inout State, machine named: String?? = nil) -> Effect<Action> {
        guard let machine = named ?? state.machine else {
            state.loadedMachine = nil
            state.images = []
            // The shell could not read the machines: its error shows as the page's (never blank).
            state.phase = EngineUnavailable.error(state.engine).map(State.Phase.failed) ?? .idle
            return .cancel(id: CancelID.load)
        }
        guard !state.engine.isKnownOff else {
            // Off: the engine-off state speaks; what was listed stays underneath for a quiet comeback.
            if state.phase == .loading { state.phase = .idle }
            return .cancel(id: CancelID.load)
        }
        state.phase = .loading
        state.loadedMachine = machine
        return fetch(machine)
    }

    /// Removes the Terminal tab's temporary container, if any.
    static func closeScratch(_ state: inout State) -> Effect<Action> {
        state.files = nil
        guard let id = state.scratch, let machine = state.machine ?? state.loadedMachine else { return .none }
        state.scratch = nil
        @Dependency(\.imagesClient) var images
        return .run { _ in await images.removeScratch(machine, id) }
    }

    /// The containers that use the selected row's image, by their image reference.
    static func loadUsers(_ state: inout State) -> Effect<Action> {
        state.users = []
        guard let row = state.selectedRow, row.image.containers > 0, let machine = state.machine else { return .none }
        @Dependency(\.containersClient) var containers
        let tags = Set(row.image.tags), rowID = row.id
        return .run { send in
            let list = (try? await containers.list(machine)) ?? []
            await send(.usersLoaded(rowID, list.filter { tags.contains($0.image) }.map { State.User(id: $0.id, name: $0.name) }))
        }
    }

    /// The machine's Docker events while the page shows; reconnects until hidden. The stream ending means the engine went away (the machine
    /// stopped, Docker restarted): reload at once, so the page shows the stopped notice, and again before each reconnect, so it shows the list
    /// when the machine is back.
    static func watchEvents(_ machine: String, containers: ContainersClient, clock: any Clock<Duration>) -> Effect<Action> {
        .run { send in
            try await EngineEventsWatch.follow(machine, containers: containers, clock: clock,
                                               event: { await send(.eventReceived) }, reload: { await send(.eventsReloadDue) })
        }
        .cancellable(id: CancelID.events, cancelInFlight: true)
    }

    static func fetch(_ machine: String) -> Effect<Action> {
        @Dependency(\.imagesClient) var images
        return .run { send in
            await send(.loaded(machine: machine, TaskResult { try await images.list(machine) }))
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    static func toast(_ state: inout State, _ text: String, clock: any Clock<Duration>) -> Effect<Action> {
        state.toast = text
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastCleared)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
