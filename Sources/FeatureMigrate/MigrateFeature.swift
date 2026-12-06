import ComposableArchitecture
import DeskKit
import Foundation

/// File > Migrate from Docker Desktop… (D-042, parity C17): find Docker Desktop, choose what to copy and the machine, copy item by item with
/// progress, Cancel between items, a result list. Docker Desktop is only read.
@Reducer
public struct MigrateFeature {
    @ObservableState
    public struct State: Equatable {
        public enum Phase: Equatable {
            case finding
            case notInstalled
            case notRunning
            case noMachine
            case reading
            case readFailed(String)
            case ready
            case copying
            case finished
        }

        /// The outcome of one item.
        public enum Outcome: Equatable {
            case copied
            case failed(String)
            case notCopied
        }

        public var phase: Phase = .finding
        public var socket: String?
        public var inventory: MigrationInventory?
        /// Running Docker machines, the target first by default (the one docker uses, else default, else the first).
        public var machines: [String] = []
        public var machine: String?
        public var targetNames = MigrationTargetNames()
        public var kinds: Set<MigrationKind> = Set(MigrationKind.allCases)

        /// Fixed when Copy is pressed.
        public var items: [MigrationItem] = []
        public var index = 0
        public var bytes: Int64 = 0
        public var outcomes: [String: Outcome] = [:]
        public var cancelRequested = false
        /// The machine docker commands use, when it is a Colima one (the default target).
        public var dockerMachine: String?

        public init(phase: Phase = .finding) { self.phase = phase }

        public var plan: MigrationPlan {
            MigrationPlan.make(inventory ?? MigrationInventory(), target: targetNames, kinds: kinds)
        }

        /// The plan for one kind alone (its count and skips whether or not it is switched on).
        public func plan(of kind: MigrationKind) -> MigrationPlan {
            MigrationPlan.make(inventory ?? MigrationInventory(), target: targetNames, kinds: [kind])
        }

        public var canCopy: Bool { phase == .ready && machine != nil && !plan.items.isEmpty }

        public func items(_ kind: MigrationKind) -> [MigrationItem] { items.filter { $0.kind == kind } }

        public var failedCount: Int { outcomes.values.filter { if case .failed = $0 { true } else { false } }.count }
        public var copiedCount: Int { outcomes.values.filter { $0 == .copied }.count }
        public var current: MigrationItem? { phase == .copying && index < items.count ? items[index] : nil }
        public var wasCancelled: Bool { outcomes.values.contains(.notCopied) }
        /// Try Again in the result: only the failed items copy again (EV3-05).
        public var canRetry: Bool { phase == .finished && failedCount > 0 }
    }

    public enum Action: Equatable {
        case onAppear
        case found(DockerDesktop.Status)
        case checkAgainTapped
        case machinesLoaded([Machine], dockerMachine: String?)
        case inventoryLoaded(Result<MigrationInventory, DeskError>)
        case machineSelected(String)
        case targetNamesLoaded(String, Result<MigrationTargetNames, DeskError>)
        case kindToggled(MigrationKind)
        case copyTapped
        case progress(Int64)
        case itemFinished(Result<Bool, DeskError>)
        case cancelTapped
        /// Try Again in the result: the failed items alone copy again; copied ones stay (EV3-05).
        case retryFailedTapped
        case doneTapped
        case delegate(Delegate)

        public enum Delegate: Equatable {
            /// Close the sheet; `copied` when anything arrived on the machine (the pages read again).
            case close(copied: Bool)
        }
    }

    enum CancelID { case copy }

    @Dependency(\.migrationClient) var migration
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.contextClient) var contextClient

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear, .checkAgainTapped:
                state.phase = .finding
                return .run { [migration] send in await send(.found(await migration.find())) }

            case .found(.notInstalled):
                state.phase = .notInstalled
                return .none
            case .found(.notRunning(let socket)):
                state.socket = socket
                state.phase = .notRunning
                return .none
            case .found(.running(let socket)):
                state.socket = socket
                state.phase = .reading
                return .run { [migration, machinesClient, contextClient] send in
                    let machines = (try? await machinesClient.list()) ?? []
                    let current = try? await contextClient.dockerContexts().first(where: \.isCurrent)?.name
                    await send(.machinesLoaded(machines, dockerMachine: current.flatMap { DockerTarget(contextName: $0).machine }))
                    await send(.inventoryLoaded(Result { try await migration.inventory(socket) }.mapError(DeskError.wrap)))
                }

            case .machinesLoaded(let machines, let dockerMachine):
                let running = machines.filter { $0.status == .running && $0.runtime == .docker }
                state.machines = running.map(\.name)
                state.dockerMachine = dockerMachine.flatMap { state.machines.contains($0) ? $0 : nil }
                if state.machine == nil || !state.machines.contains(state.machine!) {
                    state.machine = state.dockerMachine ?? (state.machines.contains(DefaultMachine.name) ? DefaultMachine.name : state.machines.first)
                }
                return .none

            case .inventoryLoaded(.failure(let error)):
                state.phase = .readFailed(error.message)
                return .none
            case .inventoryLoaded(.success(let inventory)):
                state.inventory = inventory
                guard let machine = state.machine else {
                    state.phase = .noMachine
                    return .none
                }
                return loadNames(machine)

            case .machineSelected(let name):
                guard state.phase == .ready || state.phase == .reading, state.machines.contains(name) else { return .none }
                state.machine = name
                state.phase = .reading
                return loadNames(name)

            case .targetNamesLoaded(let name, let result):
                guard name == state.machine else { return .none }
                switch result {
                case .success(let names):
                    state.targetNames = names
                    state.phase = .ready
                case .failure(let error):
                    state.phase = .readFailed(error.message)
                }
                return .none

            case .kindToggled(let kind):
                guard state.phase == .ready else { return .none }
                if state.kinds.contains(kind) { state.kinds.remove(kind) } else { state.kinds.insert(kind) }
                return .none

            case .copyTapped:
                guard state.canCopy else { return .none }
                state.items = state.plan.items
                state.index = 0
                state.bytes = 0
                state.outcomes = [:]
                state.cancelRequested = false
                state.phase = .copying
                return copy(state)

            case .progress(let bytes):
                guard state.phase == .copying else { return .none }
                state.bytes = bytes
                return .none

            case .itemFinished(let result):
                guard state.phase == .copying, let item = state.current else { return .none }
                switch result {
                case .success: state.outcomes[item.id] = .copied
                case .failure(let error): state.outcomes[item.id] = .failed(error.message)
                }
                state.index += 1
                state.bytes = 0
                if state.cancelRequested {
                    for rest in state.items[state.index...] { state.outcomes[rest.id] = .notCopied }
                    state.index = state.items.count
                }
                guard state.index < state.items.count else {
                    state.phase = .finished
                    return .none
                }
                return copy(state)

            case .cancelTapped:
                if state.phase == .copying {
                    // Between items: the one under way finishes (a half-copied image or volume would be worse than a whole one).
                    state.cancelRequested = true
                    return .none
                }
                return .send(.delegate(.close(copied: false)))

            case .retryFailedTapped:
                guard state.canRetry else { return .none }
                let failed = state.items.filter { if case .failed = state.outcomes[$0.id] { true } else { false } }
                let failedIDs = Set(failed.map(\.id))
                // The items already copied keep their place and outcome; the failed ones go last and copy again, in their order.
                state.items = state.items.filter { !failedIDs.contains($0.id) } + failed
                for item in failed { state.outcomes[item.id] = nil }
                state.index = state.items.count - failed.count
                state.bytes = 0
                state.cancelRequested = false
                state.phase = .copying
                return copy(state)

            case .doneTapped:
                return .send(.delegate(.close(copied: state.copiedCount > 0)))

            case .delegate:
                return .none
            }
        }
    }

    private func loadNames(_ machine: String) -> Effect<Action> {
        .run { [migration] send in
            await send(.targetNamesLoaded(machine, Result { try await migration.targetNames(machine) }.mapError(DeskError.wrap)))
        }
    }

    private func copy(_ state: State) -> Effect<Action> {
        guard let socket = state.socket, let machine = state.machine, let item = state.current else { return .none }
        return .run { [migration] send in
            do {
                for try await event in migration.copy(socket, machine, item) {
                    if case .bytes(let bytes) = event { await send(.progress(bytes)) }
                }
                await send(.itemFinished(.success(true)))
            } catch {
                await send(.itemFinished(.failure(DeskError.wrap(error))))
            }
        }
        .cancellable(id: CancelID.copy, cancelInFlight: true)
    }
}
