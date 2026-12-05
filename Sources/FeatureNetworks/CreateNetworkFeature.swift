import ComposableArchitecture
import DeskKit
import Foundation

/// The "New Network" sheet: a name and a driver. The parent hands in the names that are taken, so the sheet can say so before it asks the engine.
@Reducer
public struct CreateNetworkFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public static let drivers = ["bridge", "macvlan", "ipvlan"]

        public var machine: String
        public var takenNames: [String]
        public var name = ""
        public var driverIndex = 0
        public var isCreating = false
        public var failure: DeskError?

        public init(machine: String, takenNames: [String] = [], name: String = "", driverIndex: Int = 0, isCreating: Bool = false, failure: DeskError? = nil) {
            self.machine = machine
            self.takenNames = takenNames
            self.name = name
            self.driverIndex = driverIndex
            self.isCreating = isCreating
            self.failure = failure
        }

        public var trimmedName: String { name.trimmingCharacters(in: .whitespaces) }
        public var driver: String { Self.drivers[min(max(driverIndex, 0), Self.drivers.count - 1)] }

        /// One sentence about the name, or nil when it is fine or still empty.
        public var problem: String? {
            let name = trimmedName
            if name.isEmpty { return nil }
            if name.count > 64 { return "A network name has at most 64 characters" }
            let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_.-")
            let first = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")
            if name.unicodeScalars.contains(where: { !allowed.contains($0) }) || !first.contains(name.unicodeScalars.first!) {
                return "Use letters, digits, dashes, dots and underscores, starting with a letter or digit"
            }
            if takenNames.contains(name) { return "A network named \(name) already exists" }
            return nil
        }

        public var canSubmit: Bool { !trimmedName.isEmpty && problem == nil && !isCreating }
    }

    public enum Action: Equatable, Sendable {
        case nameChanged(String)
        case driverSelected(Int)
        case submit
        case createResponse(Result<Network, DeskError>)
        case cancel
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            case created(Network)
        }
    }

    @Dependency(\.networksClient) var networksClient
    @Dependency(\.dismiss) var dismiss

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .nameChanged(name):
                state.name = name
                state.failure = nil
                return .none
            case let .driverSelected(index):
                state.driverIndex = index
                return .none
            case .submit:
                guard state.canSubmit else { return .none }
                state.isCreating = true
                state.failure = nil
                let (machine, name, driver) = (state.machine, state.trimmedName, state.driver)
                return .run { [networksClient] send in
                    await send(.createResponse(Result { try await networksClient.create(machine, name, driver) }.mapError(DeskError.wrap)))
                }
            case let .createResponse(.success(network)):
                state.isCreating = false
                return .send(.delegate(.created(network)))
            case let .createResponse(.failure(error)):
                state.isCreating = false
                state.failure = error
                return .none
            case .cancel:
                return .run { _ in await dismiss() }
            case .delegate:
                return .none
            }
        }
    }
}
