import ComposableArchitecture
import Testing
@testable import FeatureSettings

@MainActor
@Test func settingsFeatureAppears() async {
    let store = TestStore(initialState: SettingsFeature.State()) { SettingsFeature() }
    await store.send(.onAppear)
}
