import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import FeatureSettings

// Case ids: docs/test-cases-updates.md (T10, Sparkle 2).

@MainActor
private func updatesStore(_ status: UpdatesStatus, calls: LockIsolated<[String]>) -> TestStoreOf<SettingsFeature> {
    let current = LockIsolated(status)
    var state = SettingsFeature.State()
    state.load = .loaded
    return TestStore(initialState: state) { SettingsFeature() } withDependencies: {
        $0.updatesClient = UpdatesClient(
            status: { current.value },
            checkForUpdates: { calls.withValue { $0.append("check") } },
            setAutomaticChecks: { on in calls.withValue { $0.append("checks \(on)") }; current.withValue { $0.automaticChecks = on } },
            setAutomaticDownloads: { on in calls.withValue { $0.append("downloads \(on)") }; current.withValue { $0.automaticDownloads = on } }
        )
        $0.diagnosticsClient.appVersion = { "0.2.1 (642)" }
    }
}

private let canUpdate = UpdatesStatus(canUpdate: true, automaticChecks: true, automaticDownloads: true,
                                      lastCheck: Date(timeIntervalSinceReferenceDate: 818_000_000))

@MainActor
@Suite struct UpdatesSettingsTests {
    @Test func CASE_UPD_01_rowsReadTheUpdater() async {
        let calls = LockIsolated<[String]>([])
        let store = updatesStore(canUpdate, calls: calls)
        await store.send(.updatesAppeared)
        await store.receive(\.updatesLoaded) {
            $0.updates = canUpdate
            $0.appVersion = "0.2.1 (642)"
        }
        #expect(calls.value.isEmpty)
    }

    @Test func CASE_UPD_02_switchesAreSparkles() async {
        let calls = LockIsolated<[String]>([])
        let store = updatesStore(canUpdate, calls: calls)
        store.exhaustivity = .off
        await store.send(.updatesAppeared)
        await store.receive(\.updatesLoaded)
        await store.send(.setAutomaticDownloads(false)) { $0.updates.automaticDownloads = false }
        await store.receive(\.updatesLoaded)
        await store.send(.setAutomaticChecks(false)) { $0.updates.automaticChecks = false }
        await store.receive(\.updatesLoaded)
        #expect(calls.value == ["downloads false", "checks false"])
        #expect(store.state.updates.automaticChecks == false && store.state.updates.automaticDownloads == false)
        // the same value again asks nothing
        await store.send(.setAutomaticChecks(false))
        #expect(calls.value.count == 2)
    }

    @Test func CASE_UPD_03_aCopyThatCannotUpdateChangesNothing() async {
        let calls = LockIsolated<[String]>([])
        let store = updatesStore(.unavailable, calls: calls)
        await store.send(.updatesAppeared)
        await store.receive(\.updatesLoaded) { $0.appVersion = "0.2.1 (642)" }
        await store.send(.setAutomaticChecks(true))
        await store.send(.setAutomaticDownloads(true))
        #expect(calls.value.isEmpty)
        #expect(store.state.updates.reason == UpdatesWords.cannotUpdate)
    }

    @Test func CASE_UPD_04_checkForUpdatesAsksTheUpdater() async {
        let calls = LockIsolated<[String]>([])
        let store = updatesStore(canUpdate, calls: calls)
        store.exhaustivity = .off
        await store.send(.checkForUpdatesTapped)
        await store.receive(\.updatesLoaded)
        #expect(calls.value == ["check"])
        #expect(store.state.updates.lastCheck == canUpdate.lastCheck)
    }

    @Test func CASE_UPD_05_lastCheckedWords() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let locale = Locale(identifier: "en_US_POSIX")
        let now = Date(timeIntervalSinceReferenceDate: 818_000_000)
        #expect(UpdatesWords.lastChecked(nil, now: now, calendar: calendar, locale: locale) == "Never")
        #expect(UpdatesWords.lastChecked(now.addingTimeInterval(-60), now: now, calendar: calendar, locale: locale).hasPrefix("Today at "))
        #expect(UpdatesWords.lastChecked(now.addingTimeInterval(-86_400), now: now, calendar: calendar, locale: locale).hasPrefix("Yesterday at "))
        #expect(UpdatesWords.lastChecked(now.addingTimeInterval(-86_400 * 5), now: now, calendar: calendar, locale: locale).hasPrefix("Nov "))   // the date, not Today or Yesterday
    }
}
