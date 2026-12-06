import CastleDesign
import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

// Machine-ux round 2: no blank page while Docker comes up (T12), project colours (T3), folds in the app's settings suite.
extension ContainersListTests {
    @MainActor @Suite struct RoundTwoTests {
        /// T12: Colima says running a few seconds before Docker answers. The page keeps "Starting default…" with the step line and the
        /// start's time, asks the list every second, and shows the list when it comes: never a blank page in between.
        @Test
        func CASE_CTRLIST_63_dockerComingUpKeepsStarting() async {
            let calls = LockIsolated(0)
            var client = ContainersClient.quiet
            client.list = { _ in
                let n = calls.withValue { $0 += 1; return $0 }
                if n <= 3 { throw DeskError.machineNotRunning("default") }
                return ContainersSamples.busy
            }
            let store = makeListStore(containers: client)
            let started = Date(timeIntervalSinceReferenceDate: 820_000_000 - 7)
            let starting = EngineState.starting(machine: "default", progress: OperationProgress(
                DeskOperation(kind: .start, machine: "default", state: .running, started: started), now: Date(timeIntervalSinceReferenceDate: 820_000_000)))
            store.state.$engine.withLock { $0 = starting }
            await load(store)
            await store.skipReceivedActions(strict: false)
            if case .starting = store.state.engineOffKind {} else { Issue.record("expected starting, got \(String(describing: store.state.engineOffKind))") }
            // Colima says running; Docker does not answer yet.
            store.state.$engine.withLock { $0 = .running(machine: "default") }
            #expect(store.state.engineOffKind == nil)   // without the page's own memory of the start this is the blank page
            await store.send(.engineChanged(from: starting))
            #expect(store.state.dockerStarting == ContainersFeature.State.DockerStarting(since: Date(timeIntervalSinceReferenceDate: 820_000_000), elapsedBefore: 7))
            #expect(store.state.engineOffKind == .starting(machine: "default", step: "Starting Docker…", elapsed: "0:07"))
            #expect(store.state.errorIsQuiet)
            // The page asks again every second until the list comes; then the list, and the starting memory is gone.
            await store.skipReceivedActions(strict: false)
            for _ in 0..<20 where !(store.state.hasLoaded && store.state.error == nil) {
                await Task.yield()
                await store.skipReceivedActions(strict: false)
            }
            #expect(store.state.containers.count == ContainersSamples.busy.count)
            #expect(store.state.dockerStarting == nil)
            #expect(store.state.engineOffKind == nil)
            #expect(calls.value >= 4)
            store.state.$engine.withLock { $0 = .unknown }
        }

        /// T12: a stop is never shown as starting: Colima saying stopped ends the starting memory at once.
        @Test
        func CASE_CTRLIST_64_stopEndsTheStartingState() async {
            var client = ContainersClient.quiet
            client.list = { _ in throw DeskError.machineNotRunning("default") }
            let store = makeListStore(containers: client, clock: TestClock())
            store.state.$engine.withLock { $0 = .running(machine: "default") }
            await load(store)
            await store.send(.machineStatusChecked(.running))
            #expect(store.state.dockerStarting != nil)
            await store.send(.machineStatusChecked(.stopped))
            #expect(store.state.dockerStarting == nil)
            #expect(store.state.engineOffKind == .stopped(machine: "default", otherRunning: nil))
            // The shell says stopped: nothing of the start is kept.
            store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
            await store.send(.engineChanged(from: .running(machine: "default")))
            #expect(store.state.dockerStarting == nil)
            store.state.$engine.withLock { $0 = .unknown }
        }

        /// T3: each of the three projects of compose-3 has its own colour, the reference's two projects keep the reference's colours
        /// (manly-commerce purple, manly-discounts teal), and a colour stays the same for a name across launches.
        @Test
        func CASE_CTRLIST_65_projectColoursDiffer() {
            let hues = ["blog", "metrics", "shop"].map(OutlineHue.project)
            #expect(Set(hues).count == 3)
            #expect(OutlineHue.project("manly-commerce") == .purple)
            #expect(OutlineHue.project("manly-discounts") == .teal)
            #expect(OutlineHue.project("shop") == OutlineHue.project("shop"))
            let project = ComposeProject.group(ContainersSamples.busy).projects.first!
            #expect(ContainersListModel.icon(project) == .projectStack(OutlineHue.project(project.name)))
        }

        /// EV-05: folds are kept in the app's settings suite (the dependency the app root sets to the private suite), never in the
        /// standard defaults domain.
        @Test
        func CASE_CTRLIST_66_foldsInTheSettingsSuite() async throws {
            let suite = "cx.castle.colima-desk.test-folds-\(UUID().uuidString)"
            let path = NSTemporaryDirectory() + suite
            let defaults = try #require(UserDefaults(suiteName: path))
            let key = ContainersFeature.foldKey("default")
            let standardBefore = UserDefaults.standard.string(forKey: key)
            let world = World(scenario: .busy20, delay: .zero, tick: .milliseconds(5))
            var state = ContainersFeature.State()
            state.$machine.withLock { $0 = "default" }
            let store = TestStore(initialState: state) { ContainersFeature() } withDependencies: {
                world.clients.install(into: &$0)
                $0.continuousClock = ImmediateClock()
                $0.hostClient = HostSpy().client
                $0.date = .constant(Date(timeIntervalSinceReferenceDate: 820_000_000))
                $0.defaultAppStorage = defaults
                $0.navigator = NavigatorClient(open: { _ in }, requests: { .finished })
            }
            store.exhaustivity = .off(showSkippedAssertions: false)
            await load(store)
            await store.send(.groupToggled("blog"))
            #expect(defaults.string(forKey: key) == "blog")
            #expect(UserDefaults.standard.string(forKey: key) == standardBefore)
            await store.send(.groupToggled("blog"))
            #expect(defaults.string(forKey: key) == "")
            defaults.removePersistentDomain(forName: path)
        }
    }
}
