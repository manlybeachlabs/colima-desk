import ComposableArchitecture
import SwiftUI

/// The Machines page view.
public struct MachinesView: View {
    let store: StoreOf<MachinesFeature>

    public init(store: StoreOf<MachinesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Machines")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-machines")
        .onAppear { store.send(.onAppear) }
    }
}
