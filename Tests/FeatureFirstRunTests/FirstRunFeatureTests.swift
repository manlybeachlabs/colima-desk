import ComposableArchitecture
import Testing
@testable import FeatureFirstRun

@MainActor
@Test func firstRunFeatureAppears() async {
    let store = TestStore(initialState: FirstRunFeature.State()) { FirstRunFeature() }
    await store.send(.onAppear)
}
