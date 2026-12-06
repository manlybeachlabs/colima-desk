import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureNetworks

/// networks-create S01 to S04: New Network's Advanced fields (IPv6, Subnet with a CIDR check, Driver).
@MainActor
@Suite struct CreateNetworkTests {
    nonisolated static let made = Network(id: "n1", name: "lab", driver: "bridge", subnet: "172.30.30.0/24", created: Date(timeIntervalSince1970: 0))

    @Test func S01_advancedFieldsGoInTheSpec() async {
        let sent = LockIsolated<NetworkCreateSpec?>(nil)
        let store = TestStore(initialState: CreateNetworkFeature.State(machine: "default")) { CreateNetworkFeature() } withDependencies: {
            $0.networksClient.createWithSpec = { _, spec in sent.setValue(spec); return Self.made }
        }
        await store.send(.nameChanged("lab")) { $0.name = "lab" }
        await store.send(.advancedToggled) { $0.showsAdvanced = true }
        await store.send(.ipv6Changed(true)) { $0.ipv6 = true }
        await store.send(.subnetChanged("172.30.30.0/24")) { $0.subnet = "172.30.30.0/24" }
        await store.send(.submit) { $0.isCreating = true }
        await store.receive(\.createResponse) { $0.isCreating = false }
        await store.receive(\.delegate, .created(Self.made))
        #expect(sent.value == NetworkCreateSpec(name: "lab", driver: "bridge", ipv6: true, subnet: "172.30.30.0/24"))
    }

    @Test func S02_badSubnetKeepsCreateOff() async {
        let store = TestStore(initialState: CreateNetworkFeature.State(machine: "default", name: "lab")) { CreateNetworkFeature() }
        #expect(store.state.canSubmit)
        await store.send(.subnetChanged("172.30.30/24")) { $0.subnet = "172.30.30/24" }
        #expect(store.state.subnetProblem == "Use an IPv4 range like 172.30.30.0/24")
        #expect(!store.state.canSubmit)
        await store.send(.submit)   // nothing happens
        await store.send(.subnetChanged("")) { $0.subnet = "" }
        #expect(store.state.canSubmit && store.state.subnetProblem == nil)
    }

    @Test func S03_plainNetworkUsesThePlainCreate() async {
        let args = LockIsolated<[String]>([])
        let store = TestStore(initialState: CreateNetworkFeature.State(machine: "default", name: "lab")) { CreateNetworkFeature() } withDependencies: {
            $0.networksClient.create = { machine, name, driver in args.setValue([machine, name, driver]); return Self.made }
        }
        await store.send(.submit) { $0.isCreating = true }
        await store.receive(\.createResponse) { $0.isCreating = false }
        await store.receive(\.delegate)
        #expect(args.value == ["default", "lab", "bridge"])
    }

    @Test func S04_words() {
        #expect(CreateNetworkSheet.message == "Containers on the same network reach each other by name. Compose makes one for each project, so you rarely need to make one yourself.")
        #expect(CreateNetworkSheet.subnetHelp == "Leave empty to let Docker choose.")
        #expect(CreateNetworkSheet.driverHelp == "macvlan and ipvlan attach to the machine's network, not your Mac's.")
    }
}
