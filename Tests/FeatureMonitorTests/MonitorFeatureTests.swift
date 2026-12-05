import ComposableArchitecture
import Testing
@testable import FeatureMonitor

@MainActor
@Test func monitorFeatureAppears() async {
    let store = TestStore(initialState: MonitorFeature.State()) { MonitorFeature() }
    await store.send(.onAppear)
}
