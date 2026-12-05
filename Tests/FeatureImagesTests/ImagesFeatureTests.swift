import ComposableArchitecture
import Testing
@testable import FeatureImages

@MainActor
@Test func imagesFeatureAppears() async {
    let store = TestStore(initialState: ImagesFeature.State()) { ImagesFeature() }
    await store.send(.onAppear)
}
