import ComposableArchitecture
import SwiftUI

/// The Images page view.
public struct ImagesView: View {
    let store: StoreOf<ImagesFeature>

    public init(store: StoreOf<ImagesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Images")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-images")
        .onAppear { store.send(.onAppear) }
    }
}
