import ComposableArchitecture
import DeskFiles
import DeskKit
import Foundation

/// The detail column: the tab bar (Info, Stats, Logs, Terminal, Files) and the chosen tab. A Compose project has Info and Logs (every member's lines).
/// Info is this job's; Logs and Terminal belong to CTR-T2, Stats and Files to CTR-T3 (their features, scoped here by name).
@Reducer
public struct DetailFeature: Sendable {
    public enum Tab: String, CaseIterable, Equatable, Sendable {
        case info, stats, logs, terminal, files

        public var title: String {
            switch self {
            case .info: "Info"
            case .stats: "Stats"
            case .logs: "Logs"
            case .terminal: "Terminal"
            case .files: "Files"
            }
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var tab: Tab = .info
        public var info: InfoFeature.State
        public var stats: StatsFeature.State?
        public var logs: LogsFeature.State?
        public var files: FilesFeature.State?

        /// `container` is the list row of the target: its name titles the tabs (Stats title, saved log name) and its state decides
        /// whether Stats asks for readings.
        public init(machine: String, target: InfoFeature.Target, tab: Tab = .info, container: Container? = nil) {
            self.info = InfoFeature.State(machine: machine, target: target)
            if case .container(let id) = target {
                stats = StatsFeature.State(machine: machine, containerID: id, name: container?.name)
                logs = LogsFeature.State(machine: machine, containerID: id, containerName: container?.name)
                files = FilesFeature.State(machine: machine, containerID: id, name: container?.name)
                if let container { stats?.isRunning = Self.streamsReadings(container) }
                self.tab = tab
            }
            if case .group(let project) = target {
                let members = ContainersListModel.sortedMembers(project.containers).map { LogMember(id: $0.id, name: ContainersListModel.groupRowName($0, in: project)) }
                logs = LogsFeature.State(machine: machine, project: project.name, members: members)
                self.tab = tab == .logs ? .logs : .info
            }
        }

        /// A running or paused container answers readings; a stopped one does not.
        static func streamsReadings(_ container: Container) -> Bool { container.state.isRunning || container.state == .paused }

        /// The tabs the bar shows.
        public var tabs: [Tab] {
            if case .group = info.target { return [.info, .logs] }
            return Tab.allCases
        }
    }

    public enum Action: Equatable, Sendable {
        case tabSelected(Tab)
        case info(InfoFeature.Action)
        case stats(StatsFeature.Action)
        case logs(LogsFeature.Action)
        /// The Terminal tab's "Try Again" for a container that is not running: ask the list to reload.
        case terminalRetryTapped
        case delegate(Delegate)
        case files(FilesFeature.Action)
        /// The list reload brought the container's current row: Stats follows its state.
        case containerReloaded(Container)
    }

    public enum Delegate: Equatable, Sendable { case refreshList }

    public init() {}

    public var body: some ReducerOf<Self> {
        Scope(state: \.info, action: \.info) { InfoFeature() }
        Reduce { state, action in
            switch action {
            case .tabSelected(let tab):
                if state.tabs.contains(tab) { state.tab = tab }
                return .none
            case .terminalRetryTapped:
                return .send(.delegate(.refreshList))
            case .containerReloaded(let container):
                let running = State.streamsReadings(container)
                let was = state.stats?.isRunning ?? running
                guard state.stats != nil else { return .none }
                if running, !was, state.tab == .stats { return .merge(.send(.stats(.runningChanged(true))), .send(.stats(.onAppear))) }
                return .send(.stats(.runningChanged(running)))
            case .files(.delegate(.openInTerminal)):
                // Open in Terminal (the Files tab's menus): the Terminal tab of this container.
                if state.tabs.contains(.terminal) { state.tab = .terminal }
                return .none
            case .info, .stats, .logs, .files, .delegate:
                return .none
            }
        }
        .ifLet(\.stats, action: \.stats) { StatsFeature() }
        .ifLet(\.logs, action: \.logs) { LogsFeature() }
        .ifLet(\.files, action: \.files) { FilesFeature() }
    }
}
