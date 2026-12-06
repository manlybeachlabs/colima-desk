import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureImages

private let t0 = Date(timeIntervalSince1970: 1_764_579_600)
private let alpine = ContainerImage(id: "sha256:" + String(repeating: "a", count: 64), tags: ["alpine:3.20"], sizeBytes: 8 << 20, created: t0, containers: 0)

@MainActor
@Suite struct ImagesM4Tests {
    /// m3-rev-3-01: the machine stops under an open Images page. The event stream ends (as the engine goes away), the list is read again at once
    /// and the page shows No machine, instead of keeping the old list and live buttons until Refresh.
    /// The sheet's images.error surface drew "Loading": back on the page, an error of the same machine stays on screen while it tries again.
    @Test func CASE_IMAGES_28_error_stays_shown_while_it_tries_again() async {
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "work" }
        state.phase = .failed(DeskError(.commandFailed, "Docker did not answer"))
        state.loadedMachine = "work"
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.date.now = t0
            $0.imagesClient.list = { _ in [alpine] }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        #expect(store.state.phase == .failed(DeskError(.commandFailed, "Docker did not answer")))
        await store.receive(\.loaded)
        #expect(store.state.phase == .loaded && store.state.images == [alpine])
        await store.skipInFlightEffects()
    }

    @Test func CASE_IMAGES_23_machine_stops_under_the_open_page() async {
        // r4-01: no "Cannot reach Docker" for 4 s before the stopped state: Docker's refusal keeps the list until the engine state says stopped;
        // only a refusal that lasts 10 s while the engine still reads as running is an error.
        let clock = TestClock()
        let now = LockIsolated(t0)
        let unreachable = DeskError(.dockerUnreachable, "Cannot reach Docker at /tmp/docker.sock")
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        state.$engine.withLock { $0 = .running(machine: "default") }
        state.images = [alpine]
        state.phase = .loaded
        state.loadedMachine = "default"
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.continuousClock = clock
            $0.date = DateGenerator { now.value }
            $0.imagesClient.list = { _ in throw unreachable }
            $0.containersClient.events = { _ in AsyncThrowingStream { $0.finish() } }
        }
        await store.send(.eventsStarted)
        await store.receive(\.eventsReloadDue)
        await store.receive(\.loaded) { $0.now = t0; $0.unreachableSince = t0 }
        #expect(store.state.phase == .loaded && store.state.images == [alpine])
        await store.send(.eventsStopped)
        store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await store.send(.engineChanged)
        #expect(store.state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        now.setValue(t0 + 11)
        await store.send(.refreshTapped)
        await store.receive(\.loaded) { $0.now = t0 + 11; $0.unreachableSince = nil; $0.images = []; $0.phase = .failed(unreachable) }
    }

    /// A burst of events reloads once, quietly (the list stays on screen).
    @Test func CASE_IMAGES_24_events_reload_quietly() async {
        let clock = TestClock()
        let lists = LockIsolated(0)
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        state.images = [alpine]
        state.phase = .loaded
        state.loadedMachine = "default"
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.continuousClock = clock
            $0.date.now = t0
            $0.imagesClient.list = { _ in lists.withValue { $0 += 1 }; return [alpine] }
            $0.containersClient.events = { _ in
                AsyncThrowingStream { c in for _ in 0..<3 { c.yield(ContainerEvent(action: "pull", id: "x", time: Date())) } }
            }
        }
        store.exhaustivity = .off
        await store.send(.eventsStarted)
        await store.receive(\.eventReceived)
        await store.receive(\.eventReceived)
        await store.receive(\.eventReceived)
        await clock.advance(by: ImagesFeature.eventsCoalesce)
        await store.receive(\.eventsReloadDue)
        await store.receive(\.loaded)
        #expect(lists.value == 1)
        #expect(store.state.phase == .loaded)
        await store.send(.eventsStopped)
    }

    /// m3-rev-3-02: a failing Docker Hub search is said on the sheet ("offline"), not swallowed; typing a full name still pulls.
    @Test func CASE_IMAGES_25_pull_search_offline_says_so() async {
        let store = TestStore(initialState: PullFeature.State(machine: "default")) { PullFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.imagesClient.search = { _, _ in throw DeskError(.commandFailed, "Docker Hub is not reachable") }
            $0.imagesClient.tags = { _ in Issue.record("tags are not asked after a failed search"); return [] }
        }
        await store.send(.referenceChanged("post")) { $0.reference = "post"; $0.isSearching = true }
        await store.receive(\.searchFailed) {
            $0.isSearching = false
            $0.hubNotice = "Offline: Docker Hub cannot be reached. Type a full image name to pull."
        }
        // The line goes away when the field is cleared, and a rate limit has its own words.
        await store.send(.referenceChanged("")) { $0.reference = ""; $0.hubNotice = nil }
        await store.send(.searchFailed("x", DeskError(.commandFailed, "Docker Hub is limiting requests")))
        #expect(store.state.hubNotice == nil)   // an answer for another query is ignored
    }

    @Test func CASE_IMAGES_26_pull_search_rate_limited_words() async {
        var state = PullFeature.State(machine: "default", reference: "post")
        state.isSearching = true
        let store = TestStore(initialState: state) { PullFeature() }
        await store.send(.searchFailed("post", DeskError(.commandFailed, "Docker Hub is limiting requests"))) {
            $0.isSearching = false
            $0.hubNotice = "Docker Hub is limiting requests. Type a full image name to pull."
        }
    }

    /// m3-rev-3-03: an image whose architecture the engine did not say shows no architecture (the default was "arm64" for every image).
    @Test func CASE_IMAGES_27_architecture_unknown_is_empty() {
        #expect(alpine.architecture == "")
    }
}

@Test func CASE_IMAGES_31_pull_failure_says_it_plainly() {
    // M50: a missing image says "Can't find …" with the next step; Docker's raw text goes under Details.
    let missing = PullSheetView.failureWords(reference: "acme/does-not-exist", message: "pull access denied for acme/does-not-exist, repository does not exist or may require authorization")
    #expect(missing.title == "Can't find acme/does-not-exist")
    #expect(missing.line == "Check the name, or sign in with docker login for a private image.")
    #expect(PullSheetView.failureWords(reference: "redis:7", message: "dial tcp: lookup registry-1.docker.io: no such host").line == "Check your internet connection and try again.")
    #expect(PullSheetView.failureWords(reference: "redis:7", message: "something else").title == "Couldn't pull redis:7")
}
