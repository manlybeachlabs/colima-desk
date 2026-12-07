import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Containers page: the containers of the selected machine grouped by Compose project, search and filter, row and group actions,
/// a delete confirm, keyboard selection, and the detail column (`DetailFeature`). See docs/spec-containers-list.md.
@Reducer
public struct ContainersFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        @Shared(.selectedMachine) public var machine: String?
        /// Whether the picked machine's Docker is on (the shell's one truth).
        @Shared(.engineState) public var engine: EngineState
        /// Where docker commands in Terminal go (nil: unknown, read as "this machine").
        @Shared(.dockerTarget) public var dockerTarget: DockerTarget?
        public var containers: [Container] = []
        public var isLoading = false
        public var hasLoaded = false
        /// The machine the list was last asked for: the page can be hidden while the selected machine changes or stops.
        public var loadedMachine: String?
        public var error: DeskError?
        /// With no machine chosen: why there is none (Colima is not installed, or `colima list` fails). nil when the list answered.
        public var machinesError: DeskError?
        /// The machine is still stopping (the list said it is not running, and Colima says `stopping`): the page says "Stopping…", not "stopped".
        public var machineStopping = false
        /// What Colima said of the machine after the list said "not running" (nil: not asked yet, or the list answered since).
        /// Only Colima's "stopped" makes the page's own read a stopped state: right after a start Colima says running while Docker is
        /// not up yet, and the list says "not running" for a few seconds (live gate, launch-start-default).
        public var machineStatusSeen: MachineStatus?
        public var search = ""
        public var isSearchFocused = false
        public var filter: ContainersFilter = .all
        public var collapsed: Set<String> = []
        /// The fold of the inactive rows is open (owner's last notes T2): folded at first, kept in the app's settings suite across launches
        /// (read on appear, written on each press, as the project folds: EV-05).
        public var inactiveOpen = false
        public var selection: ContainersSelection?
        /// Several rows selected (Select All ⌘A, ⌘-click): every selected row; empty when one row (or none) is selected. The detail
        /// then says how many are selected; Delete asks once for all of them.
        public var selectedRows: Set<ContainersSelection> = []
        /// The Sort & Filter menu's order.
        public var sort: ContainersSort = .name
        /// Containers with an action in flight, and which.
        public var busy: [String: ContainerAction] = [:]
        public var deleteTarget: ContainersDeleteTarget?
        public var detail: DetailFeature.State?
        public var toast: String?
        /// The selected container went away under the person (removed outside): the detail says so in place, no toast.
        public var removedName: String?
        /// The New Container sheet.
        @Presents public var newContainer: NewContainerFeature.State?
        /// A container New Container just made: selected (and its toast shown) once the list has it.
        public var pendingNew: PendingNew?
        public struct PendingNew: Equatable, Sendable {
            public var id: String
            public var started: Bool
        }
        /// Loading shows only when a load from nothing takes longer than 300 ms (no flash on a quick answer).
        public var loadingVisible = false
        /// When Docker first stopped answering while the engine still read as running (the grace before the error screen).
        public var unreachableSince: Date?
        /// Colima says the machine runs and Docker has not answered yet (right after a start): the page keeps the starting state, never a
        /// blank page, until the first list (T12). nil once the list came, the machine stopped or another machine was picked.
        public var dockerStarting: DockerStarting?
        public struct DockerStarting: Equatable, Sendable {
            public var since: Date
            /// The start's time so far when Colima said running (nil: the page did not see the start; no time shown).
            public var elapsedBefore: TimeInterval?
            public init(since: Date, elapsedBefore: TimeInterval?) {
                self.since = since
                self.elapsedBefore = elapsedBefore
            }
        }
        /// The line under Create Default Machine (from the Mac's memory).
        public var defaultMachineCaption: String?
        /// Docker Desktop is on this Mac (`MigrationClient.find`, read when the empty list shows): the empty state offers Migrate (D-042, C17).
        public var dockerDesktopFound = false

        public init(containers: [Container] = [], hasLoaded: Bool = false) {
            self.containers = containers
            self.hasLoaded = hasLoaded
        }

        public var content: ContainersListContent { ContainersListModel.content(containers, search: search, filter: filter, sort: sort) }
        /// Whether a row draws selected (the one selection or one of several).
        public func isSelected(_ row: ContainersSelection) -> Bool { selection == row || selectedRows.contains(row) }
        public var visibleOrder: [ContainersSelection] { ContainersListModel.visibleOrder(content, collapsed: collapsed, inactiveShown: inactiveShown) }
        /// The fold shows its rows whatever the person chose: a search has words (its matches inside the fold show), or the filter asks
        /// for stopped containers only.
        public var inactiveForced: Bool { !search.trimmingCharacters(in: .whitespaces).isEmpty || filter == .stopped }
        public var inactiveShown: Bool { InactiveFold.isShown(open: inactiveOpen, forced: inactiveForced || selectionInFold) }
        /// The selected row is in the fold (a container opened from another page, a start that failed): the fold shows it.
        public var selectionInFold: Bool {
            let content = content
            switch selection {
            case .container(let id)?: return content.inactiveLoose.contains { $0.id == id } || content.inactiveProjects.contains { $0.containers.contains { $0.id == id } }
            case .group(let name)?: return content.inactiveProjects.contains { $0.name == name }
            case nil: return false
            }
        }
        public var subtitle: String? {
            guard hasLoaded, error == nil else { return nil }
            return machine.map { "\($0) · \(ContainersListModel.subtitle(containers))" } ?? ContainersListModel.subtitle(containers)
        }
        /// The machine is not running (the list call said so).
        public var machineStopped: Bool { error?.code == .machineNotRunning }

        /// Which empty state the page shows: docker commands go here (or unknown), or they go elsewhere.
        public var emptyVariant: ContainersEmptyVariant {
            guard let machine, let target = dockerTarget, target.contextName != nil, !target.uses(machine) else { return .target }
            return .notTarget(dockerUses: target.words)
        }

        public func container(_ id: String) -> Container? { containers.first { $0.id == id } }
        public func project(_ name: String) -> ComposeProject? { ComposeProject.group(containers).projects.first { $0.name == name } }
    }

    /// What the page asks of the app root.
    public enum Delegate: Equatable, Sendable {
        /// Open the Migrate from Docker Desktop sheet.
        case migrate
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case machineChanged
        case refresh
        case listLoaded(Result<[Container], DeskError>)
        case searchChanged(String)
        case searchFocusChanged(Bool)
        case findTapped
        case filterChanged(ContainersFilter)
        case sortChanged(ContainersSort)
        /// Edit > Select All Containers (⌘A): every row on screen.
        case selectAllTapped
        /// ⌘-click: add the row to the selection, or take it out.
        case selectionToggled(ContainersSelection)
        /// Edit > Delete Immediately (⌥⌘⌫, the Option item): the selected rows go without the question.
        case deleteImmediatelyTapped
        case groupToggled(String)
        /// The fold's header: shows or folds the inactive rows (kept per page).
        case inactiveFoldToggled
        case selected(ContainersSelection?)
        case moveSelection(Int)
        case containerAction(id: String, ContainerAction)
        case groupAction(String, ContainerAction)
        case actionSucceeded(ids: [String])
        /// Several rows deleted at once: "Deleted 5 containers".
        case manyDeleted(ids: [String], count: Int)
        /// A Compose group's action or removal ended: a result per member (`ContainersClient.projectAction` / `removeProject`).
        case groupFinished(name: String, ids: [String], action: String, [ProjectMemberResult])
        case actionFailed(ids: [String], DeskError)
        case deleteTapped(ContainersSelection)
        case deleteSelectedTapped
        case deleteConfirmed
        case deleteCancelled
        case openPortTapped(String)
        case copyIDTapped(String)
        /// The right-click menu's Copy items.
        case copyTapped(String, ContainersCopy)
        /// A copy that needed the engine ended: show "Copied" or the reason.
        case copyFinished(DeskError?)
        /// Logs, Terminal, Files from the right-click menu: select the container on that tab.
        case openTabTapped(String, DetailFeature.Tab)
        /// A project's right-click Logs: select the project on its Logs tab.
        case groupLogsTapped(String)
        /// The empty list showed: look for Docker Desktop once (Migrate from Docker Desktop… in the empty state).
        case emptyShown
        case dockerDesktopChecked(Bool)
        /// "Migrate from Docker Desktop…" in the empty state: the app root opens the Migrate sheet (File > Migrate from Docker Desktop…).
        case migrateTapped
        case delegate(Delegate)
        /// Ports ▸ entry of a published port.
        case openURLTapped(URL)
        /// Mounts ▸ entry of a bind mount: show the folder in Finder.
        case revealMountTapped(String)
        /// The not-target empty state's button: make docker commands use the picked machine.
        case useForDockerTapped
        case useForDockerFinished(DeskError?)
        /// The engine-off state's buttons.
        case engineOff(EngineOffAction)
        case engineOffFailed(DeskError)
        case loadingDelayElapsed
        case unreachableStatusChecked(MachineStatus?)
        /// The + in the title row, File > New Container (⌘N), the empty state's button, an image's Run… (with its reference).
        case newContainerTapped(image: String?)
        case newContainer(PresentationAction<NewContainerFeature.Action>)
        case toastDismissed
        /// The stopped-machine state's button: show the machine on the Machines page.
        case openMachinesTapped
        /// A menu command of `ContainersCommands` (by id), forwarded by the app root.
        case menuCommand(String)
        /// Second step of choosing another row: the old detail is gone (its streams and polls cancelled), the new one starts.
        case openDetail(ContainersSelection, DetailFeature.Tab)
        case detail(DetailFeature.Action)
        /// The page is shown / hidden: follow the machine's Docker events while it shows.
        case eventsStarted
        case eventsStopped
        case eventReceived
        case eventsReloadDue
        /// With no machine chosen the page asks Colima why: nil when the machine list answered, else the reason.
        case machinesChecked(DeskError?)
        case machineStatusChecked(MachineStatus?)
        /// The shell's engine state changed (from the view): a start that reached running keeps the starting state until Docker answers.
        case engineChanged(from: EngineState)
    }

    @Dependency(\.containersClient) var containersClient
    @Dependency(\.migrationClient) var migrationClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.hostClient) var host
    @Dependency(\.continuousClock) var clock
    @Dependency(\.navigator) var navigator
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.date) var date
    /// Where the folds are kept: the app's settings suite (set by the app root; a private run's suite), never the standard domain.
    @Dependency(\.defaultAppStorage) var foldStore

    public init() {}

    private enum CancelID: Hashable { case load, toast, events, eventsReload, machinesCheck, loadingDelay, unreachableRetry, dockerStartingRetry }

    /// While Docker comes up after a start, the list is asked this often.
    static let dockerStartingRetry = Duration.seconds(1)

    /// Quiet time after the last event before the list reloads.
    static let eventsCoalesce = Duration.milliseconds(400)
    /// While Docker does not answer inside the grace, the list is asked again this often.
    static let unreachableRetry = Duration.seconds(2)

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                @Shared(.engineCapability) var capability
                state.defaultMachineCaption = DefaultMachine.caption(hostMemoryBytes: host.memoryBytes(), capability: capability)
                state.inactiveOpen = foldStore.bool(forKey: Self.inactiveOpenKey)
                if state.hasLoaded, state.loadedMachine == state.machine {
                    // Back on the page: the machine may have stopped or changed its containers while it was hidden. Reload, the list stays.
                    return load(&state)
                }
                if !state.hasLoaded || state.loadedMachine != state.machine { state.collapsed = loadFolds(state.machine) }
                if state.hasLoaded {
                    // The selected machine changed while the page was hidden (no onChange ran).
                    state.containers = []
                    state.hasLoaded = false
                    state.error = nil
                    state.selection = nil
                    state.detail = nil
                    state.busy = [:]
                }
                guard !state.isLoading else { return .none }
                return load(&state)

            case .eventsStarted:
                guard let machine = state.machine else { return .none }
                return .run { [containersClient] send in
                    // Reconnect after the stream ends or fails, until the page is hidden.
                    // The stream ending means the engine went away (the machine stopped, Docker restarted): reload at once, so the page shows
                    // the stopped notice, and again before each reconnect, so it shows the list when the machine is back.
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

            case .machinesChecked(let error):
                state.machinesError = state.machine == nil ? error : nil
                return .none

            case .machineStatusChecked(let status):
                state.machineStatusSeen = state.machineStopped ? status : nil
                state.machineStopping = status == .stopping && state.machineStopped
                if status == .running || status == .starting, state.machineStopped, state.engine.isRunning, state.engine.machine == state.machine {
                    // Colima says running, Docker says not running: Docker is still coming up (the page did not see the start). Keep asking.
                    if state.dockerStarting == nil { state.dockerStarting = State.DockerStarting(since: date.now, elapsedBefore: nil) }
                    return retryWhileDockerStarts(state)
                }
                if status == .stopped || status == .error || status == .stopping { state.dockerStarting = nil }
                return .none

            case .engineChanged(let old):
                guard let machine = state.machine else { state.dockerStarting = nil; return .none }
                if old.isBusy, old.machine == machine, state.engine == .running(machine: machine), !(state.hasLoaded && state.error == nil) {
                    // Colima says running; Docker answers a few seconds later. The starting state stays, and the list is asked now and every second.
                    state.dockerStarting = State.DockerStarting(since: date.now, elapsedBefore: old.progress?.elapsed)
                    return load(&state)
                }
                if !state.engine.isRunning, state.engine != .unknown { state.dockerStarting = nil }
                return .none

            case .eventsReloadDue:
                guard state.hasLoaded, state.machine != nil else { return .none }
                return load(&state)

            case .machineChanged:
                state.loadingVisible = false
                state.dockerStarting = nil
                state.machineStatusSeen = nil
                state.collapsed = loadFolds(state.machine)
                state.removedName = nil
                state.containers = []
                state.hasLoaded = false
                state.selection = nil
                state.detail = nil
                state.busy = [:]
                return .merge(load(&state), state.machine == nil ? .none : .send(.eventsStarted))

            case .refresh:
                return load(&state)

            case .listLoaded(.success(let containers)):
                state.unreachableSince = nil
                state.loadingVisible = false
                state.isLoading = false
                state.hasLoaded = true
                state.error = nil
                state.machineStopping = false
                state.machineStatusSeen = nil
                state.dockerStarting = nil
                state.containers = ContainersListModel.withoutHelpers(containers)
                if let pending = state.pendingNew, let made = state.container(pending.id) {
                    // New Container's result: the row selected, the toast, and Create & Start opens Logs.
                    state.pendingNew = nil
                    state.selection = .container(made.id)
                    state.detail = nil
                    state.removedName = nil
                    return .merge(.send(.openDetail(.container(made.id), pending.started ? .logs : .info)),
                                  showToast(NewContainerText.toast(made.name, started: pending.started), &state))
                }
                return syncSelection(&state)

            case .listLoaded(.failure(let error)) where error.code == .dockerUnreachable && quietUnreachable(&state):
                // Docker went away: the machine is stopping under the page, or the shell's poll has not seen the stop yet. Keep what is
                // shown (or the engine-off state), ask Colima now, and try again shortly; never the error screen in this window (M01).
                state.isLoading = false
                guard let machine = state.machine else { return .none }
                if state.dockerStarting != nil { return retryWhileDockerStarts(state) }
                let ask: Effect<Action> = .run { [machinesClient] send in
                    let status = try? await machinesClient.list().first { $0.name == machine }?.status
                    await send(.unreachableStatusChecked(status))
                }
                // Retry only inside the grace (the engine still reads as running); once it is off, the engine-off state speaks.
                guard state.unreachableSince != nil, state.error == nil else { return ask }
                return .merge(
                    ask,
                    .run { [clock] send in
                        try await clock.sleep(for: Self.unreachableRetry)
                        await send(.refresh)
                    }
                    .cancellable(id: CancelID.unreachableRetry, cancelInFlight: true)
                )

            case .unreachableStatusChecked(let status):
                // Colima says the machine is not running: the page's own read shows the stopped state at once.
                guard let status, status != .running, let machine = state.machine else { return .none }
                state.unreachableSince = nil
                state.machineStatusSeen = status
                return .merge(.cancel(id: CancelID.unreachableRetry), .send(.listLoaded(.failure(.machineNotRunning(machine)))))

            case .listLoaded(.failure(let error)):
                state.unreachableSince = nil
                state.loadingVisible = false
                state.isLoading = false
                state.hasLoaded = true
                state.error = error
                state.containers = []
                state.selection = nil
                state.detail = nil
                guard error.code == .machineNotRunning, let machine = state.machine else {
                    state.machineStopping = false
                    // Docker still coming up after a start: a failure other than "not running" is asked again too (no error screen).
                    return state.dockerStarting != nil && error.code == .dockerUnreachable ? retryWhileDockerStarts(state) : .none
                }
                // Not running is "stopped" only once it is: a machine on its way down says "Stopping…".
                return .run { [machinesClient] send in
                    let status = try? await machinesClient.list().first { $0.name == machine }?.status
                    await send(.machineStatusChecked(status))
                }

            case .searchChanged(let text):
                state.search = text
                return .none

            case .searchFocusChanged(let focused):
                state.isSearchFocused = focused
                return .none

            case .findTapped:
                state.isSearchFocused = true
                return .none

            case .filterChanged(let filter):
                state.filter = filter
                state.selectedRows = state.selectedRows.intersection(state.visibleOrder)
                return .none

            case .sortChanged(let sort):
                state.sort = sort
                return .none

            case .selectAllTapped:
                let rows = state.visibleOrder
                guard rows.count > 1 else { return select(rows.first, &state) }
                state.selectedRows = Set(rows)
                state.selection = nil
                state.detail = nil
                state.removedName = nil
                return .none

            case .selectionToggled(let row):
                var rows = state.selectedRows.isEmpty ? Set(state.selection.map { [$0] } ?? []) : state.selectedRows
                if rows.contains(row) { rows.remove(row) } else { rows.insert(row) }
                guard rows.count > 1 else {
                    state.selectedRows = []
                    return select(rows.first, &state)
                }
                state.selectedRows = rows
                state.selection = nil
                state.detail = nil
                state.removedName = nil
                return .none

            case .deleteImmediatelyTapped:
                let target: ContainersDeleteTarget? = if !state.selectedRows.isEmpty { manyTarget(state) }
                    else { state.selection.flatMap { deleteTarget($0, state) } }
                guard let target, let machine = state.machine else { return .none }
                // No question, and the question's state is never set (no frame of the dialog).
                return delete(target, machine: machine, &state)

            case .inactiveFoldToggled:
                guard !state.inactiveForced else { return .none }
                // The press turns what shows around (a selection inside keeps a folded header open: the press folds it).
                state.inactiveOpen = !state.inactiveShown
                foldStore.set(state.inactiveOpen, forKey: Self.inactiveOpenKey)
                guard !state.inactiveOpen else { return .none }
                // Folding hides the selected rows inside it: no ghost selection.
                let shown = Set(ContainersListModel.visibleOrder(state.content, collapsed: state.collapsed, inactiveShown: false))
                state.selectedRows = state.selectedRows.intersection(shown)
                if let selection = state.selection, !shown.contains(selection) { return select(nil, &state) }
                return .none

            case .groupToggled(let name) where state.content.inactiveProjects.contains(where: { $0.name == name }):
                // A project with nothing running: folded unless opened (its mark in the folded names).
                let mark = ContainersListModel.openedMark + name
                if state.collapsed.contains(mark) {
                    state.collapsed.remove(mark)
                    if case .container(let id) = state.selection, state.container(id)?.composeProject == name {
                        saveFolds(state)
                        return select(.group(name), &state)
                    }
                } else {
                    state.collapsed.insert(mark)
                }
                saveFolds(state)
                return .none

            case .groupToggled(let name):
                if state.collapsed.contains(name) {
                    state.collapsed.remove(name)
                } else {
                    state.collapsed.insert(name)
                    // Folding hides a selected member: the selection moves to its project (no ghost selection).
                    if case .container(let id) = state.selection, state.container(id)?.composeProject == name {
                        saveFolds(state)
                        return select(.group(name), &state)
                    }
                }
                saveFolds(state)
                return .none

            case .selected(let selection):
                state.selectedRows = []
                return select(selection, &state)

            case .moveSelection(let step):
                state.selectedRows = []
                return select(ContainersListModel.move(state.selection, by: step, in: state.visibleOrder), &state)

            case .containerAction(let id, let action):
                return run(action, ids: [id], &state)

            case .groupAction(let name, let action):
                guard let project = state.project(name), let machine = state.machine else { return .none }
                let ids = project.containers.filter { action == .start ? !$0.state.isRunning : action == .stop ? ($0.state.isRunning || $0.state == .paused) : true }.map(\.id)
                guard !ids.isEmpty else { return .none }
                for id in ids { state.busy[id] = action }
                // One call for the whole group: the backend orders the members (dependencies first) and answers per member.
                return .run { [containersClient] send in
                    do {
                        let results = try await containersClient.projectAction(machine, name, action)
                        await send(.groupFinished(name: name, ids: ids, action: action.rawValue, results))
                    } catch {
                        await send(.actionFailed(ids: ids, .wrap(error)))
                    }
                }

            case .groupFinished(let name, let ids, let action, let results):
                for id in ids { state.busy[id] = nil }
                for result in results { state.busy[result.id] = nil }
                return .merge(showToast(ContainersListModel.groupResultText(name, action: action, results), &state), load(&state))

            case .actionSucceeded(let ids):
                for id in ids { state.busy[id] = nil }
                return load(&state)

            case .manyDeleted(let ids, let count):
                for id in ids { state.busy[id] = nil }
                return .merge(showToast("Deleted \(count) container\(count == 1 ? "" : "s")", &state), load(&state))

            case .actionFailed(let ids, let error):
                for id in ids { state.busy[id] = nil }
                return .merge(showToast([error.message, error.recovery].compactMap { $0 }.joined(separator: ". "), &state), load(&state))

            case .deleteTapped(let selection):
                state.deleteTarget = deleteTarget(selection, state)
                return .none

            case .deleteSelectedTapped:
                if !state.selectedRows.isEmpty { state.deleteTarget = manyTarget(state); return .none }
                guard let selection = state.selection else { return .none }
                state.deleteTarget = deleteTarget(selection, state)
                return .none

            case .deleteCancelled:
                state.deleteTarget = nil
                return .none

            case .deleteConfirmed:
                guard let target = state.deleteTarget, let machine = state.machine else { return .none }
                state.deleteTarget = nil
                return delete(target, machine: machine, &state)

            case .openPortTapped(let id):
                guard let container = state.container(id), let url = ContainersListModel.portURL(container) else { return .none }
                return .run { _ in await host.openURL(url) }

            case .copyIDTapped(let id):
                return .merge(.run { _ in await host.copy(id) }, showToast("Copied", &state))

            case .copyTapped(let id, let kind):
                guard let container = state.container(id) else { return .none }
                switch kind {
                case .id: return .merge(.run { _ in await host.copy(id) }, showToast("Copied", &state))
                case .name: return .merge(.run { _ in await host.copy(container.name) }, showToast("Copied", &state))
                case .image: return .merge(.run { _ in await host.copy(container.image) }, showToast("Copied", &state))
                case .inspectJSON, .runCommand:
                    guard let machine = state.machine else { return .none }
                    return .run { [containersClient] send in
                        do {
                            let details = try await containersClient.inspect(machine, id)
                            await host.copy(kind == .runCommand ? ContainersListModel.runCommand(details) : try ContainersListModel.inspectJSON(details))
                            await send(.copyFinished(nil))
                        } catch {
                            await send(.copyFinished(.wrap(error)))
                        }
                    }
                }

            case .copyFinished(let error):
                return showToast(error.map { [$0.message, $0.recovery].compactMap { $0 }.joined(separator: ". ") } ?? "Copied", &state)

            case .openTabTapped(let id, let tab):
                guard state.container(id) != nil else { return .none }
                if state.selection == .container(id), state.detail != nil { return .send(.detail(.tabSelected(tab))) }
                state.selection = .container(id)
                state.detail = nil
                state.removedName = nil
                return .send(.openDetail(.container(id), tab))

            case .groupLogsTapped(let name):
                guard state.project(name) != nil else { return .none }
                if state.selection == .group(name), state.detail != nil {
                    return .merge(.send(.detail(.tabSelected(.logs))), .send(.detail(.logs(.onAppear))))
                }
                state.selection = .group(name)
                state.detail = nil
                state.removedName = nil
                return .send(.openDetail(.group(name), .logs))

            case .useForDockerTapped:
                guard let machine = state.machine else { return .none }
                let context = DockerContextNaming.contextName(of: machine)
                return .run { [contextClient] send in
                    do { _ = try await contextClient.useMachineContext(context); await send(.useForDockerFinished(nil)) }
                    catch { await send(.useForDockerFinished(.wrap(error))) }
                }

            case .useForDockerFinished(let error):
                if let error { return showToast([error.message, error.recovery].compactMap { $0 }.joined(separator: ". "), &state) }
                guard let machine = state.machine else { return .none }
                // The shell reads the target again on its next poll; say it now so the empty state changes at once.
                state.$dockerTarget.withLock { $0 = DockerTarget(contextName: DockerContextNaming.contextName(of: machine)) }
                return showToast("docker commands now go to \(machine).", &state)

            case .engineOff(let action):
                switch action {
                case .startTapped, .tryAgainTapped:
                    guard let machine = state.engine.machine ?? state.machine else { return .none }
                    return .run { [machinesClient] send in
                        do { try await machinesClient.start(machine) } catch { await send(.engineOffFailed(.wrap(error))) }
                    }
                case .createDefaultTapped:
                    return .run { [machinesClient, host] send in
                        do { try await createDefaultMachine(machines: machinesClient, host: host) } catch { await send(.engineOffFailed(.wrap(error))) }
                    }
                case .customizeTapped:
                    return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: "new?name=default")) }
                case .openMachinesTapped:
                    return .send(.openMachinesTapped)
                case .showOtherTapped(let other):
                    state.$machine.withLock { $0 = other }
                    return .send(.machineChanged)
                case .checkAgainTapped:
                    return .send(.refresh)
                }

            case .newContainerTapped(let image):
                guard let machine = state.machine else { return .none }
                state.newContainer = NewContainerFeature.State(machine: machine, image: image)
                return .none

            case .newContainer(.presented(.delegate(.finished(let id, let started)))):
                state.newContainer = nil
                state.pendingNew = State.PendingNew(id: id, started: started)
                return load(&state)

            case .newContainer:
                return .none

            case .loadingDelayElapsed:
                if !state.hasLoaded { state.loadingVisible = true }
                return .none

            case .engineOffFailed(let error):
                return showToast([error.message, error.recovery].compactMap { $0 }.joined(separator: ". "), &state)

            case .openURLTapped(let url):
                return .run { _ in await host.openURL(url) }

            case .revealMountTapped(let path):
                return .run { _ in await host.revealInFinder(path) }

            case .toastDismissed:
                state.toast = nil
                return .none

            case .openMachinesTapped:
                let machine = state.machine
                return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: machine)) }

            case .menuCommand(let id):
                switch id {
                case ContainersCommands.find:
                    // On the Logs tab, Find searches the log (the Logs tab's own Find shares the key).
                    if state.detail?.tab == .logs, state.detail?.logs != nil { return .send(.detail(.logs(.focusSearch))) }
                    return .send(.findTapped)
                case ContainersCommands.refresh: return .send(.refresh)
                case ContainersCommands.newContainer: return .send(.newContainerTapped(image: nil))
                case ContainersCommands.delete: return .send(.deleteSelectedTapped)
                case ContainersCommands.deleteImmediately: return .send(.deleteImmediatelyTapped)
                case ContainersCommands.selectAll: return .send(.selectAllTapped)
                case ContainersCommands.start, ContainersCommands.stop, ContainersCommands.restart:
                    let action: ContainerAction = id == ContainersCommands.start ? .start : id == ContainersCommands.stop ? .stop : .restart
                    switch state.selection {
                    case .container(let cid): return .send(.containerAction(id: cid, action))
                    case .group(let name): return .send(.groupAction(name, action))
                    case nil: return .none
                    }
                case ContainersCommands.pause, ContainersCommands.unpause:
                    // Pause acts on a running container, Resume on a paused one; anything else (a group, another state) does nothing.
                    guard case .container(let cid) = state.selection, let container = state.container(cid) else { return .none }
                    if id == ContainersCommands.pause, container.state == .running { return .send(.containerAction(id: cid, .pause)) }
                    if id == ContainersCommands.unpause, container.state == .paused { return .send(.containerAction(id: cid, .unpause)) }
                    return .none
                default:
                    // The Logs tab's menu items (LogsCommands) act on the open Logs tab.
                    guard state.detail?.tab == .logs, state.detail?.logs != nil else { return .none }
                    let logs: LogsFeature.Action? = switch id {
                    case "logs-find": .focusSearch
                    case "logs-next": .nextMatch
                    case "logs-previous": .previousMatch
                    case "logs-save": .savePressed
                    case "logs-clear": .clearPressed
                    case LogsCommands.wrap: .wrapToggled
                    case LogsCommands.bigger: .textSizeChanged(.bigger)
                    case LogsCommands.smaller: .textSizeChanged(.smaller)
                    case LogsCommands.actualSize: .textSizeChanged(.actual)
                    default: nil
                    }
                    return logs.map { .send(.detail(.logs($0))) } ?? .none
                }

            case .detail(.info(.delegate(.selectContainer(let id)))):
                return select(.container(id), &state)

            case .detail(.delegate(.refreshList)):
                return .send(.refresh)

            case .openDetail(let selection, let tab):
                guard state.selection == selection, let machine = state.machine else { return .none }
                switch selection {
                case .container(let id):
                    guard state.container(id) != nil else { return .none }
                    state.detail = DetailFeature.State(machine: machine, target: .container(id), tab: tab, container: state.container(id))
                    // The tab view stays on screen when only the container changes, so it does not appear again: start the kept tab here.
                    let kept: Effect<Action> = switch tab {
                    case .stats: .send(.detail(.stats(.onAppear)))
                    case .logs: .send(.detail(.logs(.onAppear)))
                    case .files: .send(.detail(.files(.onAppear)))
                    case .info, .terminal: .none
                    }
                    return .merge(.send(.detail(.info(.onAppear))), kept)
                case .group(let name):
                    guard let project = state.project(name) else { return .none }
                    state.detail = DetailFeature.State(machine: machine, target: .group(project), tab: tab)
                    return .merge(.send(.detail(.info(.onAppear))), state.detail?.tab == .logs ? .send(.detail(.logs(.onAppear))) : .none)
                }

            case .detail:
                return .none

            case .emptyShown:
                return .run { [migrationClient] send in
                    let status = await migrationClient.find()
                    if case .notInstalled = status { await send(.dockerDesktopChecked(false)) } else { await send(.dockerDesktopChecked(true)) }
                }

            case .dockerDesktopChecked(let found):
                state.dockerDesktopFound = found
                return .none

            case .migrateTapped:
                return .send(.delegate(.migrate))

            case .delegate:
                return .none
            }
        }
        .ifLet(\.detail, action: \.detail) { DetailFeature() }
        .ifLet(\.$newContainer, action: \.newContainer) { NewContainerFeature() }
    }

    // MARK: Helpers

    private func load(_ state: inout State) -> Effect<Action> {
        guard let machine = state.machine else {
            state.isLoading = false
            // No machine: ask Colima why, so the page says what `cdesk` says (Colima missing, Colima failing) and Try Again re-asks.
            return .run { [machinesClient] send in
                do { _ = try await machinesClient.list(); await send(.machinesChecked(nil)) }
                catch { await send(.machinesChecked(.wrap(error))) }
            }
            .cancellable(id: CancelID.machinesCheck, cancelInFlight: true)
        }
        state.machinesError = nil
        state.isLoading = true
        state.loadedMachine = machine
        let fetch: Effect<Action> = .run { [containersClient] send in
            do { await send(.listLoaded(.success(try await containersClient.list(machine)))) }
            catch { await send(.listLoaded(.failure(.wrap(error)))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
        guard !state.hasLoaded else { return fetch }
        // A load from nothing: Loading only if the answer takes longer than 300 ms.
        return .merge(fetch, .run { [clock] send in
            try await clock.sleep(for: ResourcePhase<[Container]>.showLoadingAfter)
            await send(.loadingDelayElapsed)
        }
        .cancellable(id: CancelID.loadingDelay, cancelInFlight: true))
    }

    /// Deletes what the question named (or what Delete Immediately chose): the selection moves to the next row that stays.
    private func delete(_ target: ContainersDeleteTarget, machine: String, _ state: inout State) -> Effect<Action> {
        let ids: [String]
        let removed: ContainersSelection
        switch target {
        case .container(let id, _, _): ids = [id]; removed = .container(id)
        case .group(let name, let groupIDs, _): ids = groupIDs; removed = .group(name)
        case .many(let projects, let looseIDs, _):
            return deleteMany(projects: projects, ids: looseIDs, machine: machine, &state)
        }
        // Move the selection to the next row that stays.
        if let selection = state.selection, selection == removed || ids.contains(where: { selection == .container($0) }) {
            let order = state.visibleOrder.filter { row in
                if case .container(let id) = row { return !ids.contains(id) }
                return row != removed
            }
            let index = state.visibleOrder.firstIndex(of: selection) ?? 0
            let next = state.visibleOrder.dropFirst(index).first { order.contains($0) } ?? order.last
            state.selection = next
        }
        for id in ids { state.busy[id] = .stop }
        if case .group(let name, _, _) = target {
            return .run { [containersClient] send in
                do {
                    let results = try await containersClient.removeProject(machine, name, true)
                    await send(.groupFinished(name: name, ids: ids, action: "remove", results))
                } catch {
                    await send(.actionFailed(ids: ids, .wrap(error)))
                }
            }
        }
        return .run { [containersClient] send in
            do {
                for id in ids { try await containersClient.remove(machine, id, true) }
                await send(.actionSucceeded(ids: ids))
            } catch {
                await send(.actionFailed(ids: ids, .wrap(error)))
            }
        }
    }

    /// The question for the selected rows: whole projects, and containers outside a selected project.
    private func manyTarget(_ state: State) -> ContainersDeleteTarget? {
        let projects = state.selectedRows.compactMap { row -> String? in if case .group(let name) = row { name } else { nil } }.sorted()
        let ids = state.selectedRows.compactMap { row -> String? in
            guard case .container(let id) = row, let container = state.container(id) else { return nil }
            return container.composeProject.map { projects.contains($0) } == true ? nil : id
        }.sorted()
        guard !projects.isEmpty || !ids.isEmpty else { return nil }
        let members = projects.flatMap { state.project($0)?.containers ?? [] }
        let anyRunning = (members + ids.compactMap(state.container)).contains { $0.state.isRunning }
        return .many(projects: projects, ids: ids, anyRunning: anyRunning)
    }

    /// Deletes several rows: each project in one call (dependencies first), then the containers one by one; one toast at the end.
    private func deleteMany(projects: [String], ids: [String], machine: String, _ state: inout State) -> Effect<Action> {
        let members = projects.flatMap { state.project($0)?.containers.map(\.id) ?? [] }
        let all = members + ids
        for id in all { state.busy[id] = .stop }
        state.selectedRows = []
        state.selection = nil
        state.detail = nil
        let count = all.count
        return .run { [containersClient] send in
            var failure: DeskError?
            for project in projects {
                do { _ = try await containersClient.removeProject(machine, project, true) } catch { failure = failure ?? .wrap(error) }
            }
            for id in ids {
                do { try await containersClient.remove(machine, id, true) } catch { failure = failure ?? .wrap(error) }
            }
            if let failure { await send(.actionFailed(ids: all, failure)) } else { await send(.manyDeleted(ids: all, count: count)) }
        }
    }

    /// Asks the list again in a second while Docker comes up after a start.
    private func retryWhileDockerStarts(_ state: State) -> Effect<Action> {
        guard state.dockerStarting != nil else { return .none }
        return .run { [clock] send in
            try await clock.sleep(for: Self.dockerStartingRetry)
            await send(.refresh)
        }
        .cancellable(id: CancelID.dockerStartingRetry, cancelInFlight: true)
    }

    private func select(_ selection: ContainersSelection?, _ state: inout State) -> Effect<Action> {
        guard selection != state.selection || state.detail == nil else { return .none }
        state.selection = selection
        state.removedName = nil
        guard let machine = state.machine, let selection else {
            state.detail = nil
            return .none
        }
        // Drop the old detail first: that cancels its log stream, stats and file effects. The new one opens in the next step.
        let tab = state.detail?.tab ?? .info
        state.detail = nil
        switch selection {
        case .container(let id):
            guard state.container(id) != nil else { return .none }
        case .group(let name):
            guard state.project(name) != nil else { return .none }
        }
        return .send(.openDetail(selection, tab))
    }

    /// After a reload: drop a selection that is gone, refresh the detail of the one that stays.
    private func syncSelection(_ state: inout State) -> Effect<Action> {
        if !state.selectedRows.isEmpty {
            state.selectedRows = state.selectedRows.filter { row in
                switch row {
                case .container(let id): state.container(id) != nil
                case .group(let name): state.project(name) != nil
                }
            }
            if state.selectedRows.count < 2 { state.selectedRows = [] }
        }
        guard let selection = state.selection else { return .none }
        switch selection {
        case .container(let id):
            guard state.container(id) != nil else {
                // Removed outside: the detail says "<name> was removed." where it stood.
                state.removedName = state.detail?.logs?.containerName
                state.selection = nil
                state.detail = nil
                return .none
            }
            guard state.detail != nil, let container = state.container(id) else { return .none }
            return .merge(.send(.detail(.info(.reload))), .send(.detail(.containerReloaded(container))))
        case .group(let name):
            guard let project = state.project(name) else {
                state.selection = nil
                state.detail = nil
                return .none
            }
            state.detail?.info.target = .group(project)
            return .none
        }
    }

    private func run(_ action: ContainerAction, ids: [String], _ state: inout State) -> Effect<Action> {
        guard let machine = state.machine, !ids.isEmpty else { return .none }
        for id in ids { state.busy[id] = action }
        return .run { [containersClient] send in
            do {
                for id in ids {
                    switch action {
                    case .start: try await containersClient.start(machine, id)
                    case .stop: try await containersClient.stop(machine, id)
                    case .pause: try await containersClient.pause(machine, id)
                    case .unpause: try await containersClient.unpause(machine, id)
                    case .restart: try await containersClient.restart(machine, id)
                    case .kill: try await containersClient.kill(machine, id)
                    }
                }
                await send(.actionSucceeded(ids: ids))
            } catch {
                await send(.actionFailed(ids: ids, .wrap(error)))
            }
        }
    }

    private func deleteTarget(_ selection: ContainersSelection, _ state: State) -> ContainersDeleteTarget? {
        switch selection {
        case .container(let id):
            guard let container = state.container(id) else { return nil }
            return .container(id: id, name: container.name, running: container.state.isRunning)
        case .group(let name):
            guard let project = state.project(name) else { return nil }
            return .group(name: name, ids: project.containers.map(\.id), anyRunning: project.runningCount > 0)
        }
    }

    /// Whether a `dockerUnreachable` stays quiet (ResourcePhase's rule): always while the engine is not running (the engine-off state
    /// speaks), and for `ResourcePhase.quietAfterStop` seconds from the first one while it still reads as running or unknown.
    private func quietUnreachable(_ state: inout State) -> Bool {
        if state.engine != .unknown, !state.engine.isRunning { state.unreachableSince = nil; return true }
        let now = date.now
        let since = state.unreachableSince ?? now
        state.unreachableSince = since
        return now.timeIntervalSince(since) < ResourcePhase<[Container]>.quietAfterStop
    }

    /// The folded projects of a machine, kept across launches (one key per machine).
    private func loadFolds(_ machine: String?) -> Set<String> {
        guard let machine else { return [] }
        @Shared(.appStorage(Self.foldKey(machine), store: foldStore)) var stored = ""
        return Set(stored.split(separator: "\n").map(String.init))
    }

    private func saveFolds(_ state: State) {
        guard let machine = state.machine else { return }
        @Shared(.appStorage(Self.foldKey(machine), store: foldStore)) var stored = ""
        $stored.withLock { $0 = state.collapsed.sorted().joined(separator: "\n") }
    }

    /// The app setting that keeps the fold of the inactive rows open (one per page).
    public static let inactiveOpenKey = "containersInactiveOpen"

    static func foldKey(_ machine: String) -> String {
        // Key-value observation refuses dots in a key: one key per machine, other characters as "_".
        "containersCollapsed_" + String(machine.map { $0.isLetter || $0.isNumber || $0 == "-" ? $0 : "_" })
    }

    private func showToast(_ text: String, _ state: inout State) -> Effect<Action> {
        state.toast = text
        return .run { [clock] send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastDismissed)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
