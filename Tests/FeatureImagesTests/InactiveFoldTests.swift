import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureImages

/// Owner's last notes (T2): the images no container uses fold under "Unused" at the end; the choice is kept; a search shows the matches.
@MainActor @Test func CASE_IMAGES_40_unusedFolded() async throws {
    let t0 = Date(timeIntervalSince1970: 1_764_579_600)
    let used = ContainerImage(id: "sha256:" + String(repeating: "1", count: 64), tags: ["nginx:1.27"], sizeBytes: 1 << 20, created: t0, containers: 2)
    let unused = ContainerImage(id: "sha256:" + String(repeating: "2", count: 64), tags: ["redis:7"], sizeBytes: 1 << 20, created: t0, containers: 0)
    let defaults = try #require(UserDefaults(suiteName: NSTemporaryDirectory() + "images-fold-\(UUID().uuidString)"))
    var state = ImagesFeature.State()
    state.images = [used, unused]
    state.phase = .loaded
    let redis = try #require(state.rows.first { $0.repository == "redis" })
    let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
        $0.continuousClock = ImmediateClock()
        $0.date.now = t0
        $0.defaultAppStorage = defaults
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    #expect(!store.state.inactiveShown)
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = true }
    #expect(defaults.bool(forKey: ImagesFeature.inactiveOpenKey))
    await store.send(.rowTapped(redis.id))
    #expect(store.state.selection == redis.id && store.state.selectionInFold)
    await store.send(.inactiveFoldToggled) { $0.inactiveOpen = false }
    await store.receive(\.escapePressed) { $0.selection = nil }
    await store.send(.searchChanged("red"))
    #expect(store.state.inactiveForced && store.state.inactiveShown)
    await store.send(.inactiveFoldToggled)
    #expect(!store.state.inactiveOpen && !defaults.bool(forKey: ImagesFeature.inactiveOpenKey))
}
