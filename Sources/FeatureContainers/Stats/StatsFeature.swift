import ComposableArchitecture
import DeskKit
import Foundation

/// The Stats tab of a container or a group: live charts of CPU, memory, network and disk I/O over the last two minutes.
@Reducer
public struct StatsFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case idle
            case loading
            case live
            case paused
            case notRunning
            case failed(message: String, recovery: String?)
        }

        public var target: StatsTarget
        /// The machine the container lives on; nil means the shared selected machine.
        public var machine: String?
        public var phase: Phase = .idle
        public var points: [StatsPoint] = []
        public var totals: StatsTotals?
        /// How many members the last reading summed (a group).
        public var memberCount = 0
        /// Whether the container is running (or paused: the engine still answers readings). A container that is not running gets no readings
        /// asked for: the tab says so (S45). Always true for a group.
        public var isRunning = true
        @SharedReader(.selectedMachine) var selectedMachine: String?

        public init(target: StatsTarget, machine: String? = nil) {
            self.target = target
            self.machine = machine
        }

        /// The tab of one container (what the container detail page composes).
        public init(machine: String, containerID: String, name: String? = nil) {
            self.init(target: .container(id: containerID, name: name ?? String(containerID.prefix(12))), machine: machine)
        }

        public var resolvedMachine: String? { machine ?? selectedMachine }
        public var latest: StatsPoint? { points.last }
        public var isStreaming: Bool { phase == .loading || phase == .live }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case readings([ContainerStats])
        case streamEnded
        case failed(DeskError)
        case togglePause
        case retry
        /// The list reload says the container started or stopped.
        case runningChanged(Bool)
    }

    enum CancelID { case stream }

    @Dependency(\.statsClient) var statsClient

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.phase == .idle || state.phase == .notRunning else { return .none }
                return start(&state)

            case .onDisappear:
                if state.isStreaming { state.phase = .idle }
                return .cancel(id: CancelID.stream)

            case .readings(let readings):
                guard state.isStreaming else { return .none }
                let mine = readings.filter { state.target.ids.contains($0.containerID) }
                guard !mine.isEmpty else {
                    state.phase = .loading
                    state.memberCount = 0
                    return .none
                }
                var points = state.points
                var totals = state.totals
                StatsMath.append(mine, to: &points, previous: &totals)
                state.points = points
                state.totals = totals
                state.memberCount = mine.count
                state.phase = .live
                return .none

            case .streamEnded:
                guard state.isStreaming else { return .none }
                state.phase = .notRunning
                state.memberCount = 0
                return .none

            case .failed(let error):
                guard state.isStreaming else { return .none }
                state.phase = .failed(message: error.message, recovery: error.recovery)
                return .none

            case .togglePause:
                switch state.phase {
                case .live, .loading:
                    state.phase = .paused
                    return .cancel(id: CancelID.stream)
                case .paused:
                    return start(&state, keepingPoints: true)
                default:
                    return .none
                }

            case .retry:
                return start(&state)

            case .runningChanged(let running):
                state.isRunning = running
                if !running, state.isStreaming || state.phase == .paused {
                    state.phase = .notRunning
                    state.memberCount = 0
                    return .cancel(id: CancelID.stream)
                }
                return .none
            }
        }
    }

    private func start(_ state: inout State, keepingPoints: Bool = false) -> Effect<Action> {
        if !keepingPoints {
            state.points = []
            state.totals = nil
        }
        state.memberCount = 0
        guard state.isRunning else {
            state.phase = .notRunning
            return .cancel(id: CancelID.stream)
        }
        guard let machine = state.resolvedMachine else {
            state.phase = .failed(message: "No machine is selected", recovery: "Choose a machine first")
            return .cancel(id: CancelID.stream)
        }
        state.phase = .loading
        let target = state.target
        return .run { send in
            do {
                switch target {
                case .container(let id, _):
                    for try await reading in statsClient.container(machine, id) { await send(.readings([reading])) }
                case .group:
                    for try await readings in statsClient.all(machine) { await send(.readings(readings)) }
                }
                await send(.streamEnded)
            } catch is CancellationError {
            } catch {
                await send(.failed(DeskError.wrap(error)))
            }
        }
        .cancellable(id: CancelID.stream, cancelInFlight: true)
    }
}
