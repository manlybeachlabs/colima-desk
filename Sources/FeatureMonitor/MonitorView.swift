import ComposableArchitecture
import SwiftUI

/// The Activity Monitor page view.
public struct MonitorView: View {
    let store: StoreOf<MonitorFeature>

    public init(store: StoreOf<MonitorFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack {
            Text("Activity Monitor")
                .font(.title)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-monitor")
        .onAppear { store.send(.onAppear) }
    }
}
