import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureNetworks

/// Owner's last notes (T2): networks with no container fold under "Unused" at the end; Docker's own (bridge, host, none) stay in the list.
@MainActor @Test func networks_S29_unusedFolded() async throws {
    let date = Date(timeIntervalSince1970: 1_780_000_000)
    func net(_ name: String, containers: [String] = [], driver: String = "bridge") -> Network {
        Network(id: "id-\(name)", name: name, driver: driver, subnet: "172.20.0.0/16", containers: containers, created: date)
    }
    let host = net("host", driver: "host")
    let shop = net("shop_default", containers: ["shop-web-1"])
    let backup = net("backup_net")
    #expect(host.isBuiltIn && !NetworksFeature.State.isUnused(host))
    #expect(!NetworksFeature.State.isUnused(shop) && NetworksFeature.State.isUnused(backup))
    let defaults = try #require(UserDefaults(suiteName: NSTemporaryDirectory() + "networks-fold-\(UUID().uuidString)"))
    let store = TestStore(initialState: NetworksFeature.State(phase: .loaded, networks: [host, shop, backup], loadedMachine: "default")) {
        NetworksFeature()
    } withDependencies: {
        $0.continuousClock = ImmediateClock()
        $0.defaultAppStorage = defaults
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    #expect(!store.state.inactiveShown)
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = true }
    #expect(defaults.bool(forKey: NetworksFeature.inactiveOpenKey))
    await store.send(.select(backup.id))
    #expect(store.state.selection == backup.id && store.state.selectionInFold)
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = false }
    await store.receive(\.closeDetail) { $0.selection = nil }
    await store.send(.filterChanged("backup"))
    #expect(store.state.inactiveForced && store.state.inactiveShown)
}
