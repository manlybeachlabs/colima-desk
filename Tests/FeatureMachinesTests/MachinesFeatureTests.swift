import ComposableArchitecture
import Testing
@testable import FeatureMachines

@MainActor
@Test func machinesFeatureAppears() async {
    let store = TestStore(initialState: MachinesFeature.State()) { MachinesFeature() }
    await store.send(.onAppear)
}
