import ComposableArchitecture
import DeskKit
import DeskTerminal
import Foundation

/// Opens a shell in a machine. The reducer takes it from `ExecClient` (a dependency, so tests and previews override it) and keeps it in state for
/// the Terminal tab to hand to its pane. Always equal to another, so it never makes state compare unequal.
public struct MachineTerminalOpener: Equatable, Sendable {
    public var open: @Sendable (_ machine: String, _ size: TerminalSize) async throws -> any TerminalSession
    public init(open: @escaping @Sendable (String, TerminalSize) async throws -> any TerminalSession) { self.open = open }
    public static func == (lhs: Self, rhs: Self) -> Bool { true }
}

/// A fixed picture of the terminal for snapshots (the renderer cannot draw a live terminal): the screen lines and the state of the shell.
public struct MachineTerminalPicture: Equatable, Sendable {
    public var state: TerminalState
    public var lines: [String]
    public init(state: TerminalState, lines: [String]) { self.state = state; self.lines = lines }
}

/// Info, Terminal, Stats and Logs of one machine (child of the Machines page).
@Reducer
public struct MachineDetailFeature: Sendable {
    public enum Tab: Int, Equatable, Sendable, CaseIterable {
        case info, terminal, stats, logs
        public var title: String {
            switch self {
            case .info: "Info"
            case .terminal: "Terminal"
            case .stats: "Stats"
            case .logs: "Logs"
            }
        }
        public var symbol: String {
            switch self {
            case .info: "info.circle"
            case .terminal: "terminal"
            case .stats: "chart.xyaxis.line"
            case .logs: "doc.text"
            }
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: Machine
        public var tab: Tab = .info
        public var config: MachineConfig?
        public var usage: VMUsage?
        public var engine: EngineInfo?
        public var infoError: DeskError?
        /// How the Terminal tab opens a shell in this machine (set when the detail appears).
        public var terminalOpener: MachineTerminalOpener?
        /// Snapshots only: draws this instead of a live terminal.
        public var picture: MachineTerminalPicture?
        /// The Logs tab: the machine's log files (Colima, Lima, boot console), read again every 2 s while the tab shows (follow).
        public var logs: [MachineLog] = []
        public var logsError: DeskError?
        /// The file the Logs tab shows (its title); the first one by default.
        public var logChoice: String?
        public var shownLog: MachineLog? { logs.first { $0.title == logChoice } ?? logs.first }
        /// The Stats tab: the machine's process on the Mac (Lima's host agent) read every 2 s while the tab shows; CPU and memory over the window.
        public var statsPoints: [MachineStatsPoint] = []
        /// The last reading of the process (CPU needs two readings).
        public var lastProcess: MachineProcessSample?
        public var statsError: DeskError?
        /// The machine's process memory now (from the first reading on).
        public var processMemory: Int64? { lastProcess?.memoryBytes }
        /// The CPU share now (from the second reading on).
        public var processCPU: Double? { statsPoints.last?.cpuPercent }

        public init(machine: Machine, tab: Tab = .info) {
            self.machine = machine
            self.tab = tab
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case selectTab(Tab)
        case machineUpdated(Machine)
        case infoLoaded(config: MachineConfig?, usage: VMUsage?, engine: EngineInfo?, error: DeskError?)
        case logsLoaded([MachineLog])
        case logsFailed(DeskError)
        case chooseLog(String)
        case processSampled(MachineProcessSample, at: Date)
        case processFailed(DeskError)
        case insideSampled(VMUsage)
    }

    enum CancelID { case info, logs, stats }

    /// How often the Logs tab reads the files again (it follows them).
    static let logsInterval: Duration = .seconds(2)
    /// How often the Stats tab reads the machine's process, and every how many readings it reads the inside of the machine again (disk, memory in use).
    static let statsInterval: Duration = .seconds(2)
    static let insideEvery = 5
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date

    @Dependency(\.machinesClient) var machines
    @Dependency(\.execClient) var exec

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                state.terminalOpener = MachineTerminalOpener { [exec] name, size in try await exec.machine(name, size) }
                return loadInfo(state)
            case .onDisappear:
                return .merge(.cancel(id: CancelID.info), .cancel(id: CancelID.logs), .cancel(id: CancelID.stats))
            case let .selectTab(tab):
                state.tab = tab
                if tab == .stats { return .merge(.cancel(id: CancelID.logs), readStats(&state)) }
                guard tab == .logs else { return .merge(.cancel(id: CancelID.logs), .cancel(id: CancelID.stats)) }
                let name = state.machine.name
                return .run { [machines, clock] send in
                    while true {
                        do { await send(.logsLoaded(try await machines.logs(name))) } catch { await send(.logsFailed(DeskError.wrap(error))) }
                        try await clock.sleep(for: Self.logsInterval)
                    }
                }
                .cancellable(id: CancelID.logs, cancelInFlight: true)
                .merge(with: .cancel(id: CancelID.stats))
            case let .processSampled(sample, now):
                if let last = state.lastProcess, let cpu = MachineStatsMath.cpuPercent(from: last, to: sample) {
                    state.statsPoints = MachineStatsMath.appending(MachineStatsPoint(time: now, cpuPercent: cpu, memoryBytes: sample.memoryBytes), to: state.statsPoints)
                } else if state.lastProcess?.pid != sample.pid {
                    // Another process (the machine restarted): the old line does not continue.
                    state.statsPoints = []
                }
                state.lastProcess = sample
                state.statsError = nil
                return .none
            case let .processFailed(error):
                state.statsError = error
                return .none
            case let .insideSampled(usage):
                state.usage = usage
                return .none
            case let .logsLoaded(logs):
                state.logs = logs
                state.logsError = nil
                return .none
            case let .logsFailed(error):
                state.logsError = error
                return .none
            case let .chooseLog(title):
                state.logChoice = title
                return .none
            case let .machineUpdated(machine):
                let changed = state.machine.status != machine.status
                state.machine = machine
                guard changed else { return .none }
                return state.tab == .stats ? .merge(loadInfo(state), readStats(&state)) : loadInfo(state)
            case let .infoLoaded(config, usage, engine, error):
                state.config = config
                state.usage = usage
                state.engine = engine
                state.infoError = error
                return .none
            }
        }
    }

    /// Reads the machine's process every `statsInterval` while the Stats tab shows and the machine runs; a stopped machine clears the charts.
    private func readStats(_ state: inout State) -> Effect<Action> {
        guard state.machine.status == .running else {
            state.statsPoints = []
            state.lastProcess = nil
            state.statsError = nil
            return .cancel(id: CancelID.stats)
        }
        let name = state.machine.name
        return .run { [machines, clock, date] send in
            var tick = 0
            while true {
                do { await send(.processSampled(try await machines.process(name), at: date.now)) } catch { await send(.processFailed(DeskError.wrap(error))) }
                if tick % Self.insideEvery == 0, let usage = try? await machines.usage(name) { await send(.insideSampled(usage)) }
                tick += 1
                try await clock.sleep(for: Self.statsInterval)
            }
        }
        .cancellable(id: CancelID.stats, cancelInFlight: true)
    }

    private func loadInfo(_ state: State) -> Effect<Action> {
        let name = state.machine.name
        let running = state.machine.status == .running
        return .run { [machines] send in
            do {
                let config = try await machines.config(name)
                var usage: VMUsage?
                var engine: EngineInfo?
                if running {
                    usage = try? await machines.usage(name)
                    engine = try? await machines.engineInfo(name)
                }
                await send(.infoLoaded(config: config, usage: usage, engine: engine, error: nil))
            } catch {
                await send(.infoLoaded(config: nil, usage: nil, engine: nil, error: DeskError.wrap(error)))
            }
        }
        .cancellable(id: CancelID.info, cancelInFlight: true)
    }
}
