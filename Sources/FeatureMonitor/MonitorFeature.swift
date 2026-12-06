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
        /// The picked machine's engine state: with nothing running, the page shows the engine-off state instead of an empty table (T12, T1).
        @Shared(.engineState) public var engine: EngineState
        public var machines: [MonitorMachineRow] = []
        /// nil: the table's own order (names).
        public var sort: MonitorSort?
        /// Machines whose containers are folded away.
        public var folded: Set<String> = []
        /// A row id from `MonitorRowID`.
        public var selection: String?
        public var paused = false
        /// Update Frequency (parity A1); not saved: every visit of the page starts at every second.
        public var frequency: MonitorFrequency = .everySecond
        /// When the last shown sample of each stream came (`u:<machine>` usage, `s:<machine>` containers).
        var shownAt: [String: Date] = [:]
        /// Stop asked for this row and waits for the answer (the question shows).
        public var pendingStop: MonitorStopTarget?
        /// The row Stop is stopping now.
        public var stopping: MonitorStopTarget?
        public var toast: String?
        /// Samples that came in; one number so a test can see the refresh.
        public var samples = 0
        var previous: [String: ContainerStats] = [:]
        var names: [String: String] = [:]
        /// The machines whose container names are being asked for, and the sample count of the last ask (a new ask waits a few samples).
        var namesInFlight: Set<String> = []
        var nameAsked: [String: Int] = [:]
        /// The machines whose streams run, and those whose stream ended while the machine still counts as running.
        var watching: Set<String> = []
        var ended: Set<String> = []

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

        /// The engine-off state replaces the table when nothing runs and the picked machine's engine is known to be off (no machine, stopped,
        /// starting, failed, Colima missing); a machine that runs elsewhere keeps the table.
        public var showsEngineOff: Bool {
            guard engine.isKnownOff else { return false }
            return phase == .loading || runningCount == 0
        }

        /// What Stop acts on: the selected running machine or container; nil when nothing that runs is selected.
        public var stopTarget: MonitorStopTarget? {
            guard let selection else { return nil }
            if selection.hasPrefix("m:") {
                let name = String(selection.dropFirst(2))
                guard machines.contains(where: { $0.machine.name == name && $0.machine.status == .running }) else { return nil }
                return .machine(name)
            }
            guard selection.hasPrefix("c:") else { return nil }
            let parts = selection.dropFirst(2).split(separator: "/", maxSplits: 1).map(String.init)
            guard parts.count == 2, let row = machines.first(where: { $0.machine.name == parts[0] }),
                  let container = row.containers.first(where: { $0.id == parts[1] }) else { return nil }
            return .container(machine: parts[0], id: parts[1], name: container.name)
        }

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
        case moveSelection(Int)
        case pollTick
        /// A button of the engine-off state.
        case engineOff(EngineOffTap)
        /// Update Frequency (parity A1).
        case frequencyChosen(MonitorFrequency)
        /// Stop the selected row (asks first).
        case stopTapped
        case stopConfirmed
        case stopCancelled
        case stopFinished(MonitorStopTarget, DeskError?)
        case dismissToast
    }

    enum CancelID: Hashable { case load, poll, machine(String), toast }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.containersClient) var containers
    @Dependency(\.statsClient) var stats
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard !state.paused else { return .none }
                if state.machines.isEmpty { state.phase = .loading }
                return .merge(load(), poll())
            case .onDisappear:
                return stopAll(&state)
            case .retryTapped:
                state.phase = .loading
                return .merge(stopAll(&state), load(), poll())
            case .refreshTapped:
                return .merge(stopAll(&state), load(), poll())
            case .pollTick:
                guard !state.paused else { return .none }
                return load()
            case let .engineOff(tap):
                return EngineOffEffect.run(tap, engine: state.engine, page: .monitor)
            case let .machinesLoaded(list):
                state.phase = .loaded
                let known = Dictionary(uniqueKeysWithValues: state.machines.map { ($0.machine.name, $0) })
                state.machines = list.map { machine in
                    var row = MonitorMachineRow(machine: machine)
                    if machine.status == .running, !state.ended.contains(machine.name), let old = known[machine.name] {
                        row.figures = old.figures
                        row.containers = old.containers
                    }
                    return row
                }
                let names = Set(list.map(\.name))
                if let selection = state.selection, !Self.exists(selection, in: state.machines) { state.selection = nil }
                state.folded.formIntersection(names)
                let runningNow = Set(list.filter { $0.status == .running }.map(\.name))
                // A machine that stopped is forgotten; one that is running and not watched (new, or started elsewhere) gets its streams.
                state.watching.formIntersection(runningNow)
                state.ended.formIntersection(runningNow)
                guard !state.paused else { return .none }
                let toWatch = runningNow.subtracting(state.watching).subtracting(state.ended)
                state.watching.formUnion(toWatch)
                return .merge(toWatch.sorted().map { watch($0) })
            case let .loadFailed(error):
                state.phase = .failed(error)
                return .none
            case let .containersLoaded(machine, list):
                state.namesInFlight.remove(machine)
                for c in list { state.names[c.id] = c.name }
                guard let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                for i in state.machines[index].containers.indices {
                    let id = state.machines[index].containers[i].id
                    if let name = state.names[id] { state.machines[index].containers[i].name = name }
                }
                return .none
            case let .usageSampled(machine, usage):
                guard !state.paused, let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                guard Self.due("u:\(machine)", &state, now: { date.now }) else { return .none }
                var figures = state.machines[index].figures ?? MonitorFigures()
                figures.cpu = usage.cpuPercent
                figures.memoryBytes = usage.memoryUsedBytes
                figures.memoryLimitBytes = usage.memoryTotalBytes
                state.machines[index].figures = figures
                state.samples += 1
                return .none
            case let .statsSampled(machine, list):
                guard !state.paused, let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                guard Self.due("s:\(machine)", &state, now: { date.now }) else { return .none }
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
                // An ID with no name is asked for again (a container that started after the first ask), a few samples later, never in parallel.
                guard unknown, !state.namesInFlight.contains(machine), state.samples - (state.nameAsked[machine] ?? -10) >= 5 else { return .none }
                state.namesInFlight.insert(machine)
                state.nameAsked[machine] = state.samples
                return .run { [containers] send in
                    await send(.containersLoaded(machine: machine, (try? await containers.list(machine)) ?? []))
                }
            case let .streamEnded(machine):
                // A stream that dies (the machine stopped from the menu bar, or the connection broke): its figures go to dashes, the machine
                // list is read again, and the streams are not restarted unless the machine stops and starts again (Refresh also tries again).
                guard !state.paused, state.watching.contains(machine), let index = state.machines.firstIndex(where: { $0.machine.name == machine }) else { return .none }
                state.watching.remove(machine)
                state.ended.insert(machine)
                state.machines[index].figures = nil
                state.machines[index].containers = []
                if let selection = state.selection, !Self.exists(selection, in: state.machines) { state.selection = nil }
                return .merge(.cancel(id: CancelID.machine(machine)), load())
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
                if state.paused { return stopAll(&state) }
                return .merge(load(), poll())
            case let .frequencyChosen(frequency):
                state.frequency = frequency
                state.shownAt = [:]
                return .none
            case .stopTapped:
                state.pendingStop = state.stopTarget
                return .none
            case .stopCancelled:
                state.pendingStop = nil
                return .none
            case .stopConfirmed:
                guard let target = state.pendingStop else { return .none }
                state.pendingStop = nil
                state.stopping = target
                return .run { [machines, containers] send in
                    do {
                        switch target {
                        case let .machine(name): try await machines.stop(name)
                        case let .container(machine, id, _): try await containers.stop(machine, id)
                        }
                        await send(.stopFinished(target, nil))
                    } catch {
                        await send(.stopFinished(target, .wrap(error)))
                    }
                }
            case let .stopFinished(target, error):
                if state.stopping == target { state.stopping = nil }
                state.toast = error.map { "Couldn't stop \(target.name): \($0.message)" } ?? "Stopped \(target.name)"
                return .merge(load(), .run { [clock] send in
                    try await clock.sleep(for: .seconds(3))
                    await send(.dismissToast)
                }.cancellable(id: CancelID.toast, cancelInFlight: true))
            case .dismissToast:
                state.toast = nil
                return .none
            case let .moveSelection(step):
                let ids = state.rows.flatMap { row -> [String] in
                    [MonitorRowID.machine(row.id)] + (state.folded.contains(row.id) ? [] : row.containers.map { MonitorRowID.container(machine: row.id, id: $0.id) })
                }
                guard !ids.isEmpty else { return .none }
                let current = state.selection.flatMap { ids.firstIndex(of: $0) }
                let next = current.map { min(max($0 + step, 0), ids.count - 1) } ?? (step > 0 ? 0 : ids.count - 1)
                state.selection = ids[next]
                return .none
            }
        }
    }

    /// The sample of stream `key` shows now under the chosen frequency (and is then the last shown).
    /// Every second shows every sample without reading the clock.
    static func due(_ key: String, _ state: inout State, now: () -> Date) -> Bool {
        guard state.frequency != .everySecond else { return true }
        let now = now()
        guard state.frequency.shows(elapsed: state.shownAt[key].map { now.timeIntervalSince($0) }) else { return false }
        state.shownAt[key] = now
        return true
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

    /// The machine list is read again every few seconds, so a machine started or stopped elsewhere shows up.
    private func poll() -> Effect<Action> {
        .run { [clock] send in
            for await _ in clock.timer(interval: .seconds(10)) { await send(.pollTick) }
        }
        .cancellable(id: CancelID.poll, cancelInFlight: true)
    }

    private func stopAll(_ state: inout State) -> Effect<Action> {
        state.watching = []
        state.ended = []
        return .merge([.cancel(id: CancelID.load), .cancel(id: CancelID.poll)] + state.machines.map { .cancel(id: CancelID.machine($0.machine.name)) })
    }
}
