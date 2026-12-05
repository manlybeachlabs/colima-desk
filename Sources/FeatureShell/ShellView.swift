import ComposableArchitecture
import SwiftUI

/// The Shell page view.
public struct ShellView: View {
    let store: StoreOf<ShellFeature>

    public init(store: StoreOf<ShellFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Shell")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-shell")
        .onAppear { store.send(.onAppear) }
    }
}
