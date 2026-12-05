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
        public var containers: [Container] = []
        public var isLoading = false
        public var hasLoaded = false
        public var error: DeskError?
        public var search = ""
        public var isSearchFocused = false
        public var filter: ContainersFilter = .all
        public var collapsed: Set<String> = []
        public var selection: ContainersSelection?
        /// Containers with an action in flight, and which.
        public var busy: [String: ContainerAction] = [:]
        public var deleteTarget: ContainersDeleteTarget?
        public var detail: DetailFeature.State?
        public var toast: String?

        public init(containers: [Container] = [], hasLoaded: Bool = false) {
            self.containers = containers
            self.hasLoaded = hasLoaded
        }

        public var content: ContainersListContent { ContainersListModel.content(containers, search: search, filter: filter) }
        public var visibleOrder: [ContainersSelection] { ContainersListModel.visibleOrder(content, collapsed: collapsed) }
        public var subtitle: String? { hasLoaded && error == nil ? ContainersListModel.subtitle(containers) : nil }
        /// The machine is not running (the list call said so).
        public var machineStopped: Bool { error?.code == .machineNotRunning }

        public func container(_ id: String) -> Container? { containers.first { $0.id == id } }
        public func project(_ name: String) -> ComposeProject? { ComposeProject.group(containers).projects.first { $0.name == name } }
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
        case groupToggled(String)
        case selected(ContainersSelection?)
        case moveSelection(Int)
        case containerAction(id: String, ContainerAction)
        case groupAction(String, ContainerAction)
        case actionSucceeded(ids: [String])
        case actionFailed(ids: [String], DeskError)
        case deleteTapped(ContainersSelection)
        case deleteSelectedTapped
        case deleteConfirmed
        case deleteCancelled
        case openPortTapped(String)
        case copyIDTapped(String)
        case toastDismissed
        /// The stopped-machine state's button: show the machine on the Machines page.
        case openMachinesTapped
        /// A menu command of `ContainersCommands` (by id), forwarded by the app root.
        case menuCommand(String)
        case detail(DetailFeature.Action)
    }

    @Dependency(\.containersClient) var containersClient
    @Dependency(\.hostClient) var host
    @Dependency(\.continuousClock) var clock
    @Dependency(\.navigator) var navigator

    public init() {}

    private enum CancelID: Hashable { case load, toast }

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard !state.hasLoaded, !state.isLoading else { return .none }
                return load(&state)

            case .machineChanged:
                state.containers = []
                state.hasLoaded = false
                state.selection = nil
                state.detail = nil
                state.busy = [:]
                return load(&state)

            case .refresh:
                return load(&state)

            case .listLoaded(.success(let containers)):
                state.isLoading = false
                state.hasLoaded = true
                state.error = nil
                state.containers = containers
                return syncSelection(&state)

            case .listLoaded(.failure(let error)):
                state.isLoading = false
                state.hasLoaded = true
                state.error = error
                state.containers = []
                state.selection = nil
                state.detail = nil
                return .none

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
                return .none

            case .groupToggled(let name):
                if state.collapsed.contains(name) { state.collapsed.remove(name) } else { state.collapsed.insert(name) }
                return .none

            case .selected(let selection):
                return select(selection, &state)

            case .moveSelection(let step):
                return select(ContainersListModel.move(state.selection, by: step, in: state.visibleOrder), &state)

            case .containerAction(let id, let action):
                return run(action, ids: [id], &state)

            case .groupAction(let name, let action):
                guard let project = state.project(name) else { return .none }
                let ids = project.containers.filter { action == .start ? !$0.state.isRunning : action == .stop ? $0.state.isRunning : true }.map(\.id)
                return run(action, ids: ids, &state)

            case .actionSucceeded(let ids):
                for id in ids { state.busy[id] = nil }
                return load(&state)

            case .actionFailed(let ids, let error):
                for id in ids { state.busy[id] = nil }
                return .merge(showToast(error.message, &state), load(&state))

            case .deleteTapped(let selection):
                state.deleteTarget = deleteTarget(selection, state)
                return .none

            case .deleteSelectedTapped:
                guard let selection = state.selection else { return .none }
                state.deleteTarget = deleteTarget(selection, state)
                return .none

            case .deleteCancelled:
                state.deleteTarget = nil
                return .none

            case .deleteConfirmed:
                guard let target = state.deleteTarget, let machine = state.machine else { return .none }
                state.deleteTarget = nil
                let ids: [String]
                let removed: ContainersSelection
                switch target {
                case .container(let id, _, _): ids = [id]; removed = .container(id)
                case .group(let name, let groupIDs, _): ids = groupIDs; removed = .group(name)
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
                return .run { [containersClient] send in
                    do {
                        for id in ids { try await containersClient.remove(machine, id, true) }
                        await send(.actionSucceeded(ids: ids))
                    } catch {
                        await send(.actionFailed(ids: ids, .wrap(error)))
                    }
                }

            case .openPortTapped(let id):
                guard let container = state.container(id), let url = ContainersListModel.portURL(container) else { return .none }
                return .run { _ in await host.openURL(url) }

            case .copyIDTapped(let id):
                return .merge(.run { _ in await host.copy(id) }, showToast("Copied", &state))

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
                case ContainersCommands.delete: return .send(.deleteSelectedTapped)
                case ContainersCommands.start, ContainersCommands.stop, ContainersCommands.restart:
                    let action: ContainerAction = id == ContainersCommands.start ? .start : id == ContainersCommands.stop ? .stop : .restart
                    switch state.selection {
                    case .container(let cid): return .send(.containerAction(id: cid, action))
                    case .group(let name): return .send(.groupAction(name, action))
                    case nil: return .none
                    }
                default:
                    // The Logs tab's menu items (LogsCommands) act on the open Logs tab.
                    guard state.detail?.tab == .logs, state.detail?.logs != nil else { return .none }
                    let logs: LogsFeature.Action? = switch id {
                    case "logs-find": .focusSearch
                    case "logs-next": .nextMatch
                    case "logs-previous": .previousMatch
                    case "logs-save": .savePressed
                    case "logs-clear": .clearPressed
                    default: nil
                    }
                    return logs.map { .send(.detail(.logs($0))) } ?? .none
                }

            case .detail(.info(.delegate(.selectContainer(let id)))):
                return select(.container(id), &state)

            case .detail:
                return .none
            }
        }
        .ifLet(\.detail, action: \.detail) { DetailFeature() }
    }

    // MARK: Helpers

    private func load(_ state: inout State) -> Effect<Action> {
        guard let machine = state.machine else {
            state.isLoading = false
            return .none
        }
        state.isLoading = true
        return .run { [containersClient] send in
            do { await send(.listLoaded(.success(try await containersClient.list(machine)))) }
            catch { await send(.listLoaded(.failure(.wrap(error)))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    private func select(_ selection: ContainersSelection?, _ state: inout State) -> Effect<Action> {
        guard selection != state.selection || state.detail == nil else { return .none }
        state.selection = selection
        guard let machine = state.machine, let selection else {
            state.detail = nil
            return .none
        }
        switch selection {
        case .container(let id):
            guard state.container(id) != nil else { state.detail = nil; return .none }
            // Keep the chosen tab when moving between containers.
            let tab = state.detail.map(\.tab) ?? .info
            state.detail = DetailFeature.State(machine: machine, target: .container(id), tab: tab)
        case .group(let name):
            guard let project = state.project(name) else { state.detail = nil; return .none }
            state.detail = DetailFeature.State(machine: machine, target: .group(project))
        }
        return .send(.detail(.info(.onAppear)))
    }

    /// After a reload: drop a selection that is gone, refresh the detail of the one that stays.
    private func syncSelection(_ state: inout State) -> Effect<Action> {
        guard let selection = state.selection else { return .none }
        switch selection {
        case .container(let id):
            guard state.container(id) != nil else {
                state.selection = nil
                state.detail = nil
                return .none
            }
            return state.detail == nil ? .none : .send(.detail(.info(.reload)))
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

    private func showToast(_ text: String, _ state: inout State) -> Effect<Action> {
        state.toast = text
        return .run { [clock] send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastDismissed)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
