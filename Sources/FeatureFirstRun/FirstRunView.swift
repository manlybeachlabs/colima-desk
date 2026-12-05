import ComposableArchitecture
import SwiftUI

/// The First Run page view.
public struct FirstRunView: View {
    let store: StoreOf<FirstRunFeature>

    public init(store: StoreOf<FirstRunFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("First Run")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-first-run")
        .onAppear { store.send(.onAppear) }
    }
}
