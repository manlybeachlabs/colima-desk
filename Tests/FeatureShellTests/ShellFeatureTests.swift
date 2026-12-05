import ComposableArchitecture
import Testing
@testable import FeatureShell

@MainActor
@Test func shellFeatureAppears() async {
    let store = TestStore(initialState: ShellFeature.State()) { ShellFeature() }
    await store.send(.onAppear)
}
