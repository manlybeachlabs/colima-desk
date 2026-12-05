import ComposableArchitecture
import Testing
@testable import FeatureMenuBar

@MainActor
@Test func menuBarFeatureAppears() async {
    let store = TestStore(initialState: MenuBarFeature.State()) { MenuBarFeature() }
    await store.send(.onAppear)
}
