import ComposableArchitecture
import DeskKit

/// The New Volume sheet: one name field, checked while typing; Create asks the engine.
@Reducer
public struct NewVolumeFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var name = ""
        /// Names that exist already (a new volume may not reuse one).
        public var existing: Set<String>
        public var isCreating = false
        /// The reason the engine gave when Create failed.
        public var failure: String?

        public init(machine: String, existing: Set<String> = [], name: String = "", failure: String? = nil) {
            self.machine = machine
            self.existing = existing
            self.name = name
            self.failure = failure
        }

        /// One plain sentence when the typed name is not allowed; nil for an empty or allowed name.
        public var problem: String? { failure ?? NewVolumeFeature.problem(for: name, existing: existing) }
        public var canCreate: Bool { !name.isEmpty && NewVolumeFeature.problem(for: name, existing: existing) == nil && !isCreating }
    }

    public enum Action: Equatable, Sendable {
        case nameChanged(String)
        case createTapped
        case cancelTapped
        case created(Volume)
        case createFailed(DeskError)
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            case created(Volume)
            case cancelled
        }
    }

    @Dependency(\.volumesClient) var volumes

    public init() {}

    /// Docker's rule: a letter or digit first, then letters, digits, dot, dash or underscore; at least two characters.
    public static func problem(for name: String, existing: Set<String>) -> String? {
        if name.isEmpty { return nil }
        if existing.contains(name) { return "A volume named \(name) already exists" }
        if name.count < 2 { return "Use at least two characters" }
        if let first = name.first, !(first.isASCII && (first.isLetter || first.isNumber)) { return "Start with a letter or a digit" }
        if name.contains(where: { !($0.isASCII && ($0.isLetter || $0.isNumber)) && !"._-".contains($0) }) {
            return "Use letters, digits, dot, dash and underscore only"
        }
        return nil
    }

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .nameChanged(name):
                state.name = name
                state.failure = nil
                return .none
            case .createTapped:
                guard state.canCreate else { return .none }
                state.isCreating = true
                state.failure = nil
                let (machine, name) = (state.machine, state.name)
                return .run { send in
                    do { await send(.created(try await volumes.create(machine, name))) }
                    catch { await send(.createFailed(.wrap(error))) }
                }
            case .cancelTapped:
                return .send(.delegate(.cancelled))
            case let .created(volume):
                state.isCreating = false
                return .send(.delegate(.created(volume)))
            case let .createFailed(error):
                state.isCreating = false
                state.failure = error.message
                return .none
            case .delegate:
                return .none
            }
        }
    }
}
