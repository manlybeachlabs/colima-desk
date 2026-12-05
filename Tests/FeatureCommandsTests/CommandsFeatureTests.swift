import ComposableArchitecture
import Testing
@testable import FeatureCommands

@MainActor
@Test func commandsFeatureAppears() async {
    let store = TestStore(initialState: CommandsFeature.State()) { CommandsFeature() }
    await store.send(.onAppear)
}
