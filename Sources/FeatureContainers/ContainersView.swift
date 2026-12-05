import ComposableArchitecture
import SwiftUI

/// The Containers page view.
public struct ContainersView: View {
    let store: StoreOf<ContainersFeature>

    public init(store: StoreOf<ContainersFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Containers")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-containers")
        .onAppear { store.send(.onAppear) }
    }
}
