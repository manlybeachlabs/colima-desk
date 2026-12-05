import ComposableArchitecture
import DeskKit
import Foundation

/// The Info tab: a container's inspect details, or a Compose group's members and working folder.
@Reducer
public struct InfoFeature: Sendable {
    public enum Target: Equatable, Sendable {
        case container(String)
        case group(ComposeProject)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var target: Target
        public var details: ContainerDetails?
        public var isLoading = false
        public var error: DeskError?

        public init(machine: String, target: Target, details: ContainerDetails? = nil) {
            self.machine = machine
            self.target = target
            self.details = details
        }

        /// Identifies what the detail shows (machine and container or project): tab views take it as their `.id` so a new target starts them again.
        public var targetKey: String {
            switch target {
            case .container(let id): "\(machine)/container/\(id)"
            case .group(let project): "\(machine)/project/\(project.name)"
            }
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case reload
        case detailsLoaded(Result<ContainerDetails, DeskError>)
        case copy(String)
        case showInFinder
        case memberTapped(String)
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            case selectContainer(String)
        }
    }

    @Dependency(\.containersClient) var containers
    @Dependency(\.hostClient) var host

    public init() {}

    private enum CancelID: Hashable { case load }

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.details == nil else { return .none }
                return load(&state)
            case .reload:
                return load(&state)
            case .detailsLoaded(.success(let details)):
                state.isLoading = false
                state.error = nil
                state.details = details
                return .none
            case .detailsLoaded(.failure(let error)):
                state.isLoading = false
                state.error = error
                return .none
            case .copy(let text):
                return .run { _ in await host.copy(text) }
            case .showInFinder:
                guard case .group(let project) = state.target, let dir = project.workingDir else { return .none }
                return .run { _ in await host.revealInFinder(dir) }
            case .memberTapped(let id):
                return .send(.delegate(.selectContainer(id)))
            case .delegate:
                return .none
            }
        }
    }

    private func load(_ state: inout State) -> Effect<Action> {
        guard case .container(let id) = state.target else { return .none }
        state.isLoading = true
        state.error = nil
        let machine = state.machine
        return .run { send in
            do { await send(.detailsLoaded(.success(try await containers.inspect(machine, id)))) }
            catch { await send(.detailsLoaded(.failure(.wrap(error)))) }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }
}
