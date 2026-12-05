import ComposableArchitecture
import SwiftUI

/// The Menu Bar page view.
public struct MenuBarView: View {
    let store: StoreOf<MenuBarFeature>

    public init(store: StoreOf<MenuBarFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Menu Bar")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-menu-bar")
        .onAppear { store.send(.onAppear) }
    }
}
