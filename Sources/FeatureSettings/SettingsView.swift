import ComposableArchitecture
import SwiftUI

/// The Settings page view.
public struct SettingsView: View {
    let store: StoreOf<SettingsFeature>

    public init(store: StoreOf<SettingsFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Settings")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-settings")
        .onAppear { store.send(.onAppear) }
    }
}
