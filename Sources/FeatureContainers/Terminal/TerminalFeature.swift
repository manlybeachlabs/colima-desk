// STUB: owned by a-ctr-logs / a-ctr-stats, replace freely
import CastleDesign
import ComposableArchitecture
import SwiftUI

/// The Terminal tab of a container's detail (stub until a-ctr-logs fills it). Keep the names, `init(machine:containerID:)` and `.onAppear`.
@Reducer
public struct TerminalFeature: Sendable {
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

/// The Terminal tab view (stub).
public struct TerminalView: View {
    let store: StoreOf<TerminalFeature>
    public init(store: StoreOf<TerminalFeature>) { self.store = store }
    public var body: some View {
        QuietNote("Terminal comes soon.")
            .padding(CastleSpace.l)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .accessibilityIdentifier("containers-terminal")
            .onAppear { store.send(.onAppear) }
    }
}
