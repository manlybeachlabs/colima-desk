import ComposableArchitecture
import DeskKit
import Testing
@testable import FeatureContainers

extension ContainersListTests {
    /// machine-ux A0: New Container opens on the picked machine with the image of Run…; Cancel closes it; no machine, no sheet.
    @Test func CASE_CTRLIST_60_newContainerSkeleton() async {
        let store = makeListStore(machine: "default")
        await store.send(.newContainerTapped(image: "alpine:latest"))
        #expect(store.state.newContainer == NewContainerFeature.State(machine: "default", image: "alpine:latest"))
        await store.send(.newContainer(.presented(.cancelTapped)))
        await store.receive(\.newContainer.dismiss)
        #expect(store.state.newContainer == nil)
        let none = makeListStore(machine: nil)
        await none.send(.newContainerTapped(image: nil))
        #expect(none.state.newContainer == nil)
    }
}
