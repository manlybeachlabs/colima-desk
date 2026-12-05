import ComposableArchitecture
import SwiftUI

/// The Kubernetes page view.
public struct KubernetesView: View {
    let store: StoreOf<KubernetesFeature>

    public init(store: StoreOf<KubernetesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Kubernetes")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-kubernetes")
        .onAppear { store.send(.onAppear) }
    }
}
