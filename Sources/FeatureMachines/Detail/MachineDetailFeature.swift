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

/// Info and Terminal of one machine (child of the Machines page).
@Reducer
public struct MachineDetailFeature: Sendable {
    public enum Tab: Int, Equatable, Sendable, CaseIterable {
        case info, terminal, logs
        public var title: String {
            switch self {
            case .info: "Info"
            case .terminal: "Terminal"
            case .logs: "Logs"
            }
        }
        public var symbol: String {
            switch self {
            case .info: "info.circle"
            case .terminal: "terminal"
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
    }

    enum CancelID { case info, logs }

    /// How often the Logs tab reads the files again (it follows them).
    static let logsInterval: Duration = .seconds(2)
    @Dependency(\.continuousClock) var clock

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
                return .merge(.cancel(id: CancelID.info), .cancel(id: CancelID.logs))
            case let .selectTab(tab):
                state.tab = tab
                guard tab == .logs else { return .cancel(id: CancelID.logs) }
                let name = state.machine.name
                return .run { [machines, clock] send in
                    while true {
                        do { await send(.logsLoaded(try await machines.logs(name))) } catch { await send(.logsFailed(DeskError.wrap(error))) }
                        try await clock.sleep(for: Self.logsInterval)
                    }
                }
                .cancellable(id: CancelID.logs, cancelInFlight: true)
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
                return changed ? loadInfo(state) : .none
            case let .infoLoaded(config, usage, engine, error):
                state.config = config
                state.usage = usage
                state.engine = engine
                state.infoError = error
                return .none
            }
        }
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
