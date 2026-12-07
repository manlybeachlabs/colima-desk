import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import ColimaDesk

// Case ids: docs/test-cases-updates.md (T10, Sparkle 2).

private let realKey = "rz4nAlLFq5KsYAqMmNMiMfO9uMBzOOhf2Nka/ErZRW4="   // any 32-byte key that is not the placeholder

private func settings(feed: String = UpdateFeed.releaseURL, key: String = realKey, id: String? = LaunchOptions.releaseBundleIdentifier,
                      app: Bool = true) -> UpdateSettings {
    UpdateSettings(info: ["SUFeedURL": feed, "SUPublicEDKey": key], bundleIdentifier: id, isAppBundle: app)
}

struct UpdateSettingsTests {
    @Test func CASE_UPD_06_whoUpdatesItself() {
        // the release id with a real key on the public feed updates itself
        #expect(settings().canRun)
        // the placeholder key never updates
        #expect(!settings(key: UpdateFeed.placeholderKey).canRun)
        #expect(settings(key: UpdateFeed.placeholderKey).reason?.contains("no update key") == true)
        // a test copy never reaches the public feed; with a local test feed it may
        #expect(!settings(id: "cx.castle.colima-desk.test").canRun)
        #expect(settings(feed: "http://127.0.0.1:8765/appcast.xml", id: "cx.castle.colima-desk.test").canRun)
        #expect(settings(feed: "http://localhost:8765/appcast.xml", id: "cx.castle.colima-desk.updatetest").canRun)
        // swift run and the tests (no app bundle), no feed
        #expect(!settings(app: false).canRun)
        #expect(!settings(feed: "").canRun)
        #expect(UpdateSettings.userAgent(version: "0.2.1") == "ColimaDesk/0.2.1")
    }

    @Test func CASE_UPD_07_feedIsTheOneConstant() {
        #expect(UpdateFeed.releaseURL == "https://colima-desk.github.io/updates/appcast.xml")
        #expect(Data(base64Encoded: UpdateFeed.placeholderKey)?.count == 32)
    }
}

@MainActor
struct UpdatesMenuTests {
    @Test func CASE_UPD_08_appMenuCheckForUpdates() async {
        let calls = LockIsolated(0)
        let store = TestStore(initialState: RootFeature.State()) { RootFeature() } withDependencies: {
            $0.updatesClient.checkForUpdates = { calls.withValue { $0 += 1 } }
        }
        await store.send(.checkForUpdatesMenuTapped)
        #expect(calls.value == 1)
    }
}
