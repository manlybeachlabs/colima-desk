import ComposableArchitecture
import DeskKit

/// The Commands page: copyable terminal commands for the selected machine.
@Reducer
public struct CommandsFeature: Sendable {
    public enum Phase: Equatable, Sendable {
        case noMachine
        case loading
        case loaded
        case failed(DeskError)
        case notInstalled
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var phase: Phase = .noMachine
        /// The machine whose commands show.
        public var machine: Machine?
        public var groups: [CommandGroup] = []
        /// The id of the command copied last.
        public var copied: String?
        @Shared(.selectedMachine) public var selected: String?

        public init() {}

        /// What the menu item "Copy Docker Context Command" copies: built from the selected machine, so it works on every page and is never
        /// the command of an earlier machine.
        public var copyDockerContextCommand: String? {
            selected.map { "docker context use \(CommandBuilder.contextName($0))" }
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case selectedMachineChanged(String?)
        case loaded(Machine, MachineConfig)
        case loadFailed(DeskError)
        case retryTapped
        case copyTapped(id: String, command: String)
        case copyDone(id: String)
    }

    enum CancelID { case load }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.hostClient) var host

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear, .retryTapped:
                return load(state.selected, &state)
            case let .selectedMachineChanged(name):
                guard name != state.machine?.name || state.phase != .loaded else { return .none }
                return load(name, &state)
            case let .loaded(machine, config):
                state.machine = machine
                state.groups = CommandBuilder.groups(machine: machine, config: config)
                state.phase = .loaded
                return .none
            case let .loadFailed(error):
                state.machine = nil
                state.groups = []
                state.phase = error.code == .colimaNotInstalled ? .notInstalled : .failed(error)
                return .none
            case let .copyTapped(id, command):
                return .run { [host] send in
                    await host.copy(command)
                    await send(.copyDone(id: id))
                }
            case let .copyDone(id):
                state.copied = id
                return .none
            }
        }
    }

    private func load(_ name: String?, _ state: inout State) -> Effect<Action> {
        guard let name else {
            state.phase = .noMachine
            state.machine = nil
            state.groups = []
            return .cancel(id: CancelID.load)
        }
        state.phase = .loading
        return .run { [machines] send in
            do {
                async let machine = machines.details(name)
                async let config = machines.config(name)
                try await send(.loaded(machine, config))
            } catch {
                await send(.loadFailed(.wrap(error)))
            }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }
}
