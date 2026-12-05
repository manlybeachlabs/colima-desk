import ComposableArchitecture
import DeskKit
import Foundation

/// The Activity Monitor page: machines and the containers running in them, with figures that refresh while the page is open.
@Reducer
public struct MonitorFeature: Sendable {
    public enum Phase: Equatable, Sendable {
        case loading
        case loaded
        case failed(DeskError)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var phase: Phase = .loading
        public var machines: [MonitorMachineRow] = []
        /// nil: the table's own order (names).
        public var sort: MonitorSort?
        /// Machines whose containers are folded away.
        public var folded: Set<String> = []
        /// A row id from `MonitorRowID`.
        public var selection: String?
        public var paused = false
        /// Samples that came in; one number so a test can see the refresh.
        public var samples = 0
        var previous: [String: ContainerStats] = [:]
        var names: [String: String] = [:]
        var requestedNames: Set<String> = []

        public init() {}

        /// A named machine row first, containers in the sort order under it.
        public var rows: [MonitorMachineRow] {
            let machines = MonitorMath.ordered(machines, sort: sort, name: { $0.machine.name }, figures: { $0.figures })
            return machines.map { row in
                var row = row
                row.containers = MonitorMath.ordered(row.containers, sort: sort, name: { $0.name }, figures: { $0.figures })
                return row
            }
        }

        public var totals: MonitorTotals {
            var totals = MonitorTotals()
            var cpuWeight = 0.0, cpus = 0.0
            for row in machines where row.machine.status == .running {
                totals.machines += 1
                totals.containers += row.containers.count
                if let f = row.figures {
                    cpuWeight += f.cpu * Double(row.machine.cpus)
                    totals.memoryBytes += f.memoryBytes
                    totals.memoryLimitBytes += f.memoryLimitBytes
                }
                cpus += Double(row.machine.cpus)
                for c in row.containers {
                    totals.networkBytesPerSecond += c.figures.networkBytesPerSecond
                    totals.diskBytesPerSecond += c.figures.diskBytesPerSecond
                }
            }
            totals.cpu = cpus > 0 ? cpuWeight / cpus : 0
            return totals
        }

        public var runningCount: Int { machines.filter { $0.machine.status == .running }.count }

        /// What Open does with the selected row.
        public var openRequest: NavigationRequest? {
            guard let selection else { return nil }
            if selection.hasPrefix("m:") {
                return NavigationRequest(page: .machines, selection: String(selection.dropFirst(2)))
            }
            guard selection.hasPrefix("c:") else { return nil }
            let parts = selection.dropFirst(2).split(separator: "/", maxSplits: 1).map(String.init)
            guard parts.count == 2 else { return nil }
            return NavigationRequest(page: .containers, selection: parts[1], machine: parts[0])
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case machinesLoaded([Machine])
        case loadFailed(DeskError)
        case containersLoaded(machine: String, [Container])
        case usageSampled(machine: String, VMUsage)
        case statsSampled(machine: String, [ContainerStats])
        case streamEnded(machine: String)
        case retryTapped
        case refreshTapped
        case headerTapped(MonitorColumn)
        case foldToggled(String)
        case rowSelected(String?)
        case openTapped
        case pauseToggled
    }

    enum CancelID: Hashable { case load, machine(String) }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.containersClient) var containers
    @Dependency(\.statsClient) var stats
    @Dependency(\.navigator) var navigator

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard !state.paused else { return .none }
                if state.machines.isEmpty { state.phase = .loading }
                return load()
            case .onDisappear:
                return stopAll(state)
            case .retryTapped:
                state.phase = .loading
                return .merge(stopAll(state), load())
            case .refreshTapped:
                return .merge(stopAll(state), load())
            case let .machinesLoaded(list):
                state.phase = .loaded
                let known = Dictionary(uniqueKeysWithValues: state.machines.map { ($0.machine.name, $0) })
                state.machines = list.map { machine in
                    var row = MonitorMachineRow(machine: machine)
                    if machine.status == .running, let old = known[machine.name] {
                        row.figures = old.figures
                        row.containers = old.containers
                    }
                    return row
                }
                let names = Set(list.map(\.name))
                if let selection = state.selection, !Self.exists(selection, in: state.machines) { state.selection = nil }
                state.folded.formIntersection(names)
                guard !state.paused else { return .none }
                return .merge(list.filter { $0.status == .running }.map { watch($0.name) })
            case let .loadFailed(error):
                state.phase = .failed(error)
                return .none
            case let .containersLoaded(machine, list):
                for c in list { state.names[c.id] = c.name }
                guard let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                for i in state.machines[index].containers.indices {
                    let id = state.machines[index].containers[i].id
                    if let name = state.names[id] { state.machines[index].containers[i].name = name }
                }
                return .none
            case let .usageSampled(machine, usage):
                guard !state.paused, let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                var figures = state.machines[index].figures ?? MonitorFigures()
                figures.cpu = usage.cpuPercent
                figures.memoryBytes = usage.memoryUsedBytes
                figures.memoryLimitBytes = usage.memoryTotalBytes
                state.machines[index].figures = figures
                state.samples += 1
                return .none
            case let .statsSampled(machine, list):
                guard !state.paused, let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                var rows: [MonitorContainerRow] = []
                var unknown = false
                for sample in list {
                    let key = "\(machine)/\(sample.containerID)"
                    let figures = MonitorMath.figures(sample, before: state.previous[key])
                    state.previous[key] = sample
                    if state.names[sample.containerID] == nil { unknown = true }
                    rows.append(MonitorContainerRow(id: sample.containerID, name: state.names[sample.containerID] ?? String(sample.containerID.prefix(12)), figures: figures))
                }
                let live = Set(list.map { "\(machine)/\($0.containerID)" })
                for key in state.previous.keys where key.hasPrefix("\(machine)/") && !live.contains(key) { state.previous[key] = nil }
                state.machines[index].containers = rows
                var machineFigures = state.machines[index].figures ?? MonitorFigures()
                machineFigures.networkBytesPerSecond = rows.reduce(0) { $0 + $1.figures.networkBytesPerSecond }
                machineFigures.diskBytesPerSecond = rows.reduce(0) { $0 + $1.figures.diskBytesPerSecond }
                state.machines[index].figures = machineFigures
                if let selection = state.selection, !Self.exists(selection, in: state.machines) { state.selection = nil }
                state.samples += 1
                guard unknown, !state.requestedNames.contains(machine) else { return .none }
                state.requestedNames.insert(machine)
                return .run { [containers] send in
                    if let list = try? await containers.list(machine) { await send(.containersLoaded(machine: machine, list)) }
                }
            case .streamEnded:
                return .none
            case let .headerTapped(column):
                // Name starts ascending, figures start with the biggest; a third press goes back to the table's own order.
                let first = column == .name
                if let sort = state.sort, sort.column == column {
                    state.sort = sort.ascending == first ? MonitorSort(column: column, ascending: !first) : nil
                } else {
                    state.sort = MonitorSort(column: column, ascending: first)
                }
                return .none
            case let .foldToggled(name):
                if state.folded.contains(name) {
                    state.folded.remove(name)
                } else {
                    state.folded.insert(name)
                    if let selection = state.selection, selection.hasPrefix("c:\(name)/") { state.selection = MonitorRowID.machine(name) }
                }
                return .none
            case let .rowSelected(id):
                state.selection = id
                return .none
            case .openTapped:
                guard let request = state.openRequest else { return .none }
                return .run { [navigator] _ in navigator.open(request) }
            case .pauseToggled:
                state.paused.toggle()
                if state.paused { return stopAll(state) }
                return load()
            }
        }
    }

    static func exists(_ selection: String, in machines: [MonitorMachineRow]) -> Bool {
        machines.contains { row in
            selection == MonitorRowID.machine(row.machine.name) || row.containers.contains { selection == MonitorRowID.container(machine: row.machine.name, id: $0.id) }
        }
    }

    private func load() -> Effect<Action> {
        .run { [machines] send in
            do { await send(.machinesLoaded(try await machines.list())) } catch { await send(.loadFailed(.wrap(error))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }

    private func watch(_ name: String) -> Effect<Action> {
        .merge(
            .run { [stats] send in
                do { for try await usage in stats.machine(name) { await send(.usageSampled(machine: name, usage)) } } catch {}
                await send(.streamEnded(machine: name))
            },
            .run { [stats] send in
                do { for try await list in stats.all(name) { await send(.statsSampled(machine: name, list)) } } catch {}
                await send(.streamEnded(machine: name))
            }
        )
        .cancellable(id: CancelID.machine(name), cancelInFlight: true)
    }

    private func stopAll(_ state: State) -> Effect<Action> {
        .merge([.cancel(id: CancelID.load)] + state.machines.map { .cancel(id: CancelID.machine($0.machine.name)) })
    }
}
