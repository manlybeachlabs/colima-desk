import ComposableArchitecture
import Testing
@testable import FeatureContainers

@MainActor
@Test func containersFeatureAppears() async {
    let store = TestStore(initialState: ContainersFeature.State()) { ContainersFeature() }
    await store.send(.onAppear)
}
