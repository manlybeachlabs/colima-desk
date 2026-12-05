import ComposableArchitecture
import DeskKit

/// The Machines page. Placeholder state; the page's job fills it (see docs/tca-conventions.md).
@Reducer
public struct MachinesFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public init() {}
    }

    public enum Action: Equatable, Sendable {
        case onAppear
    }

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { _, action in
            switch action {
            case .onAppear:
                return .none
            }
        }
    }
}
