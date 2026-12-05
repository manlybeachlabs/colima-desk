import ComposableArchitecture
import SwiftUI

/// The Volumes page view.
public struct VolumesView: View {
    let store: StoreOf<VolumesFeature>

    public init(store: StoreOf<VolumesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Volumes")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-volumes")
        .onAppear { store.send(.onAppear) }
    }
}
