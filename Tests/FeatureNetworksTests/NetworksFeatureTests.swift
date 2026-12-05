import ComposableArchitecture
import Testing
@testable import FeatureNetworks

@MainActor
@Test func networksFeatureAppears() async {
    let store = TestStore(initialState: NetworksFeature.State()) { NetworksFeature() }
    await store.send(.onAppear)
}
