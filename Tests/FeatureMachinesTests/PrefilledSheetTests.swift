import ComposableArchitecture
import DeskKit
import Testing
@testable import FeatureMachines

/// machine-ux A0: the route `new?name=<n>` opens the New Machine sheet with the name; only the first machine becomes docker's target (D-037).
@MainActor @Suite struct PrefilledSheetTests {
    @Test func CASE_MCH_60_firstMachineActivates() async {
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: []))
        await store.send(.newMachinePrefilled(name: "default"))
        #expect(store.state.sheet?.config.name == "default")
        #expect(store.state.sheet?.config.activate == true)
        #expect(store.state.sheet?.mode == .create)
    }

    @Test func CASE_MCH_61_laterMachineAsksLater() async {
        let store = pageStore(state: MachinesFeature.State(load: .loaded, machines: [Machine(name: "default", status: .running)]))
        await store.send(.newMachinePrefilled(name: "work"))
        #expect(store.state.sheet?.config.name == "work")
        #expect(store.state.sheet?.config.activate == false)
    }
}
