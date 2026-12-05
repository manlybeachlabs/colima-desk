import ComposableArchitecture
import SwiftUI

/// The Networks page view.
public struct NetworksView: View {
    let store: StoreOf<NetworksFeature>

    public init(store: StoreOf<NetworksFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Networks")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-networks")
        .onAppear { store.send(.onAppear) }
    }
}
