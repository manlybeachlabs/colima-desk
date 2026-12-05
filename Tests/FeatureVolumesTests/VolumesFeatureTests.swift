import ComposableArchitecture
import Testing
@testable import FeatureVolumes

@MainActor
@Test func volumesFeatureAppears() async {
    let store = TestStore(initialState: VolumesFeature.State()) { VolumesFeature() }
    await store.send(.onAppear)
}
