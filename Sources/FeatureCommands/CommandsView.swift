import ComposableArchitecture
import SwiftUI

/// The Commands page view.
public struct CommandsView: View {
    let store: StoreOf<CommandsFeature>

    public init(store: StoreOf<CommandsFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Commands")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-commands")
        .onAppear { store.send(.onAppear) }
    }
}
