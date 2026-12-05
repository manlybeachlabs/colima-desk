import ComposableArchitecture
import Testing
@testable import FeatureKubernetes

@MainActor
@Test func kubernetesFeatureAppears() async {
    let store = TestStore(initialState: KubernetesFeature.State()) { KubernetesFeature() }
    await store.send(.onAppear)
}
