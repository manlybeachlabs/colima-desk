import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureVolumes

/// Owner's last notes (T2): the volumes no container uses fold under "Unused" at the end; the choice is kept; a search shows the matches.
@MainActor @Test func volumes_S32_unusedFolded() async throws {
    let epoch = Date(timeIntervalSince1970: 1_780_000_000)
    let db = Volume(name: "shop_db-data", created: epoch, sizeBytes: 412_000_000, usedBy: ["shop-db-1"])
    let scratch = Volume(name: "scratch", created: epoch, sizeBytes: 4_000_000)
    let defaults = try #require(UserDefaults(suiteName: NSTemporaryDirectory() + "volumes-fold-\(UUID().uuidString)"))
    func make(_ state: VolumesFeature.State) -> TestStoreOf<VolumesFeature> {
        let store = TestStore(initialState: state) { VolumesFeature() } withDependencies: {
            $0.volumesClient.list = { _ in [db, scratch] }
            $0.containersClient = ContainersClient()
            $0.hostClient = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in })
            $0.continuousClock = ImmediateClock()
            $0.defaultAppStorage = defaults
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        return store
    }
    let store = make(VolumesFeature.State(machine: "default", status: .loaded, volumes: [db, scratch]))
    #expect(!store.state.inactiveShown && store.state.shownRows.map(\.name) == ["shop_db-data"])
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = true }
    #expect(store.state.shownRows.map(\.name) == ["shop_db-data", "scratch"])
    #expect(defaults.bool(forKey: VolumesFeature.inactiveOpenKey))
    await store.send(.rowTapped(scratch.id)) { $0.selection = scratch.id }
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = false }
    await store.receive(\.closeDetailTapped) { $0.selection = nil }
    #expect(!store.state.inactiveShown)
    // A selected unused volume (a new one is selected) keeps the fold shown, folded or not.
    await store.send(.rowTapped(scratch.id)) { $0.selection = scratch.id }
    #expect(store.state.inactiveShown && !store.state.inactiveOpen)
    await store.send(.closeDetailTapped) { $0.selection = nil }
    await store.send(.queryChanged("scr"))
    #expect(store.state.inactiveForced && store.state.inactiveShown && store.state.shownRows.map(\.name) == ["scratch"])
    await store.send(.inactiveFoldToggled)
    #expect(!store.state.inactiveOpen)
    // The choice is read again by the next page (a relaunch).
    defaults.set(true, forKey: VolumesFeature.inactiveOpenKey)
    let again = make(VolumesFeature.State(machine: "default", status: .loaded, volumes: [db, scratch]))
    await again.send(.onAppear)
    #expect(again.state.inactiveOpen)
    await again.skipInFlightEffects()
}
