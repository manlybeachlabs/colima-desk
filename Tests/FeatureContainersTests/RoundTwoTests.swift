import CastleDesign
import AppKit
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
    
        /// C8: Sort & Filter sorts by name, status (running first) or created (newest first), and shows all, running or stopped.
        @Test
        func CASE_CTRLIST_67_sortAndFilter() {
            let base = Date(timeIntervalSinceReferenceDate: 800_000_000)
            func make(_ name: String, _ state: ContainerState, age: Double, project: String? = nil) -> Container {
                var labels: [String: String] = [:]
                if let project { labels["com.docker.compose.project"] = project; labels["com.docker.compose.service"] = name }
                return Container(id: name, name: name, image: "alpine:3.20", state: state, status: "", created: base.addingTimeInterval(-age), labels: labels,
                                 composeProject: project, composeService: project == nil ? nil : name)
            }
            let all = [make("beta", .exited, age: 10), make("alpha", .running, age: 30), make("gamma", .paused, age: 5),
                       make("web", .exited, age: 1, project: "zed"), make("api", .running, age: 100, project: "abc")]
            let byName = ContainersListModel.content(all, search: "", filter: .all, sort: .name)
            #expect(byName.allLoose.map(\.name) == ["alpha", "gamma", "beta"])   // active first (T2), by name in each part
            #expect(byName.allProjects.map(\.name) == ["abc", "zed"])
            let byStatus = ContainersListModel.content(all, search: "", filter: .all, sort: .status)
            #expect(byStatus.allLoose.map(\.name) == ["alpha", "gamma", "beta"])
            #expect(byStatus.allProjects.map(\.name) == ["abc", "zed"])
            let byCreated = ContainersListModel.content(all, search: "", filter: .all, sort: .created)
            #expect(byCreated.allLoose.map(\.name) == ["gamma", "alpha", "beta"])
            #expect(byCreated.allProjects.map(\.name) == ["abc", "zed"])
            #expect(ContainersListModel.content(all, search: "", filter: .running).allLoose.map(\.name) == ["alpha"])
            #expect(ContainersListModel.content(all, search: "", filter: .stopped).allLoose.map(\.name) == ["gamma", "beta"])
            #expect(ContainersListModel.content(all, search: "", filter: .stopped).allProjects.map(\.name) == ["zed"])
            #expect(ContainersSort.allCases.map(\.title) == ["Name", "Status", "Created"])
            #expect(ContainersFilter.allCases.map(\.title) == ["All", "Running", "Stopped"])
        }

        /// C8: the menu's choices reach the page's order (arrow keys follow it).
        @Test
        func CASE_CTRLIST_68_sortChangesTheOrder() async {
            let store = makeListStore()
            await load(store)
            await store.send(.sortChanged(.status))
            #expect(store.state.sort == .status)
            let loose = store.state.content.allLoose
            #expect(loose.first?.state == .running)
            #expect(loose.last.map { !$0.state.isRunning } == true)
            await store.send(.filterChanged(.stopped))
            #expect(store.state.content.allLoose.allSatisfy { !$0.state.isRunning })
            #expect(store.state.content.allProjects.map(\.name) == ["metrics", "blog", "shop"])   // metrics' paused member ranks before exited ones
        }

        /// C13: Select All (⌘A) selects every row; Delete asks once for all of them ("Delete 3 projects and 6 containers?"); after the
        /// delete the list is empty and the toast counts what went.
        @Test
        func CASE_CTRLIST_69_selectAllDeleteAsksOnce() async {
            let store = makeListStore()
            await load(store)
            await store.send(.inactiveFoldToggled)   // the fold open: every row shows, so every row is selected
            await store.send(.menuCommand(ContainersCommands.selectAll))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.selectedRows.count == store.state.visibleOrder.count)
            #expect(store.state.selection == nil && store.state.detail == nil)
            let total = store.state.containers.count
            #expect(ContainersListModel.multiSelectionText(store.state.selectedRows) == "3 projects and \(total) containers selected")
            await store.send(.menuCommand(ContainersCommands.delete))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.deleteTarget == .many(projects: ["blog", "metrics", "shop"], ids: store.state.content.allLoose.map(\.id).sorted(), anyRunning: true))
            #expect(store.state.deleteTarget?.title == "Delete 3 projects and 6 containers?")
            await store.send(.deleteConfirmed)
            await store.receive(\.manyDeleted)
            await store.skipReceivedActions(strict: false)
            #expect(store.state.containers.isEmpty)
            #expect(store.state.selectedRows.isEmpty)
        }

        /// D-042 (parity C17): the empty list looks for Docker Desktop; found (running or not), the empty state offers "Migrate from Docker
        /// Desktop…", which asks the app root for the Migrate sheet; not installed, no link.
        @Test
        func CASE_CTRLIST_72_emptyStateOffersMigrate() async {
            let store = makeListStore()
            store.dependencies.migrationClient.find = { .notRunning(socket: "/tmp/docker.sock") }
            await store.send(.emptyShown)
            await store.receive(\.dockerDesktopChecked) { $0.dockerDesktopFound = true }
            await store.send(.migrateTapped)
            await store.receive(.delegate(.migrate))
            store.dependencies.migrationClient.find = { .notInstalled }
            await store.send(.emptyShown)
            await store.receive(\.dockerDesktopChecked) { $0.dockerDesktopFound = false }
        }

        /// ⌘ counts only on a real mouse click: an Accessibility press (no mouse event) with ⌘ read as held selects one row, as a plain
        /// click does (containers-list step 20 failed on two Macs: the second row joined a multi-selection with no detail).
        @Test
        func CASE_CTRLIST_70_accessibilityPressNeverCommandClicks() {
            #expect(ContainersListModel.isCommandClick(eventType: .leftMouseUp, flags: .command))
            #expect(!ContainersListModel.isCommandClick(eventType: .leftMouseUp, flags: []))
            #expect(!ContainersListModel.isCommandClick(eventType: nil, flags: .command))
            #expect(!ContainersListModel.isCommandClick(eventType: .keyDown, flags: .command))
            #expect(!ContainersListModel.isCommandClick(eventType: .appKitDefined, flags: .command))
        }

        /// C13: ⌘-click adds and removes rows; Delete Immediately (⌥⌘⌫) deletes the selected rows with no question; a plain click
        /// selects one row again.
        @Test
        func CASE_CTRLIST_70_commandClickAndDeleteImmediately() async {
            let store = makeListStore()
            await load(store)
            let cache = id(store, "cache"), docs = id(store, "docs")
            await store.send(.selected(.container(cache)))
            await store.send(.selectionToggled(.container(docs)))
            #expect(store.state.selectedRows == [.container(cache), .container(docs)])
            await store.send(.selectionToggled(.container(docs)))
            #expect(store.state.selectedRows.isEmpty && store.state.selection == .container(cache))
            await store.send(.selectionToggled(.container(docs)))
            await store.send(.selectionToggled(.group("blog")))
            #expect(store.state.selectedRows.count == 3)
            await store.send(.menuCommand(ContainersCommands.deleteImmediately))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.deleteTarget == nil)
            #expect(store.state.container(cache) == nil && store.state.container(docs) == nil)
            #expect(store.state.project("blog") == nil)
            #expect(store.state.containers.count == 20 - 2 - 4)
            await store.send(.selected(.group("shop")))
            #expect(store.state.selectedRows.isEmpty && store.state.selection == .group("shop"))
            // The commands sit in the Edit menu: Select All Containers, Delete Container… ⌘⌫, Delete Container Immediately ⌥⌘⌫.
            let edit = ContainersCommands.commands.filter { $0.menu == .edit }.map(\.id)
            #expect(edit.contains(ContainersCommands.selectAll) && edit.contains(ContainersCommands.delete) && edit.contains(ContainersCommands.deleteImmediately))
        }
    
        /// Helper containers (a volume's Files tab, an image's Terminal and Files tabs, volume import: label cx.castle.colima-desk.helper)
        /// are never a row, never counted, never in a Compose group.
        @Test
        func CASE_CTRLIST_71_helperContainersHidden() async {
            var helper = ContainersSamples.busy.last!
            helper.id = "helper0001"; helper.name = "fake_container_9"; helper.state = .running
            helper.labels = [ContainersListModel.helperLabel: "volume"]
            var groupedHelper = helper
            groupedHelper.id = "helper0002"; groupedHelper.composeProject = "shop"
            groupedHelper.labels["com.docker.compose.project"] = "shop"
            var client = ContainersClient.quiet
            let extra = [helper, groupedHelper]
            client.list = { _ in ContainersSamples.busy + extra }
            let store = makeListStore(containers: client)
            await load(store)
            #expect(store.state.containers.count == ContainersSamples.busy.count)
            #expect(store.state.container("helper0001") == nil && store.state.container("helper0002") == nil)
            #expect(store.state.subtitle == "default · \(ContainersSamples.busy.filter { $0.state.isRunning }.count) running")
            #expect(store.state.project("shop")?.containers.count == ContainersSamples.busy.filter { $0.composeProject == "shop" }.count)
            #expect(ContainersListModel.helperLabel == "cx.castle.colima-desk.helper")
        }
    }
}
