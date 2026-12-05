// STUB: owned by a-ctr-logs / a-ctr-stats, replace freely
import CastleDesign
import ComposableArchitecture
import SwiftUI

/// The Stats tab of a container's detail (stub until a-ctr-stats fills it). Keep the names, `init(machine:containerID:)` and `.onAppear`.
@Reducer
public struct StatsFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var containerID: String
        public init(machine: String, containerID: String) {
            self.machine = machine
            self.containerID = containerID
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
    }

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { _, _ in .none }
    }
}

/// The Stats tab view (stub).
public struct StatsView: View {
    let store: StoreOf<StatsFeature>
    public init(store: StoreOf<StatsFeature>) { self.store = store }
    public var body: some View {
        QuietNote("Stats comes soon.")
            .padding(CastleSpace.l)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .accessibilityIdentifier("containers-stats")
            .onAppear { store.send(.onAppear) }
    }
}
