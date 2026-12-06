import CastleDesign
import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

// ux mission A4: the list on the reference numbers, projects first-class, the full right-click menu.
extension ContainersListTests {
    @MainActor @Suite struct OutlineTests {
        /// M14, M30, M32: child icon 13 pt right of its project's, rows touch at 48, slots 24 apart ending 20 from the list's edge.
        @Test
        func CASE_CTRLIST_47_outlineMetrics() {
            #expect(OutlineRowMetrics.iconLeading(level: 1) - OutlineRowMetrics.iconLeading(level: 0) == 13)
            // The reference's numbers from the list's left edge (refs/orbstack/ax/containers-1280x800.txt): stack at 29, member at 42,
            // disclosure 11 to 26, names at 65 and 78, Link / Stop / Trash centres 276 / 300 / 324.
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.iconLeading(level: 0) == 29)
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.iconLeading(level: 1) == 42)
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.disclosureCentre - OutlineRowMetrics.disclosureWidth / 2 == 11)
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.iconLeading(level: 0) + OutlineRowMetrics.projectIcon + OutlineRowMetrics.iconGap == 65)
            #expect(OutlineRowMetrics.pitch == 48)
            let cell = ContainersView.listWidth - 2 * OutlineRowMetrics.inset
            #expect(OutlineRowMetrics.slotCentre(0, cellWidth: cell) - OutlineRowMetrics.slotCentre(1, cellWidth: cell) == 24)
            let lastEnd = OutlineRowMetrics.inset + OutlineRowMetrics.slotCentre(0, cellWidth: cell) + OutlineRowMetrics.slot / 2
            #expect(ContainersView.listWidth - lastEnd == 16)
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.slotCentre(0, cellWidth: cell) == 324)
            #expect(OutlineRowMetrics.inset + OutlineRowMetrics.slotCentre(2, cellWidth: cell) == 276)
            #expect(OutlineRowMetrics.titleSize == 15 && OutlineRowMetrics.subtitleSize == 13)
        }

        /// M29, Q1: a project's state button keeps its slot (Stop All while any runs, else Start All); the trailing count is "running/all".
        @Test
        func CASE_CTRLIST_48_projectSlotAndCount() {
            let shop = ComposeProject.group(ContainersSamples.busy).projects.first { $0.name == "shop" }!
            #expect(ContainersListModel.groupStateAction(shop).action == .stop)
            #expect(ContainersListModel.projectCount(shop) == "\(shop.runningCount)/\(shop.containers.count)")
            var stopped = shop
            stopped.containers = shop.containers.map { var c = $0; c.state = .exited; return c }
            #expect(ContainersListModel.groupStateAction(stopped).action == .start)
            #expect(ContainersListModel.projectCount(stopped) == "0/\(shop.containers.count)")
        }

        /// M44: members sort by service, then replica number.
        @Test
        func CASE_CTRLIST_49_membersSorted() {
            func member(_ service: String, _ n: Int) -> Container {
                Container(id: "\(service)\(n)", name: "p-\(service)-\(n)", image: "x", state: .running, status: "", created: Date(timeIntervalSince1970: 0),
                          ports: [], labels: ["com.docker.compose.container-number": "\(n)"], composeProject: "p", composeService: service)
            }
            let sorted = ContainersListModel.sortedMembers([member("web", 10), member("db", 1), member("web", 2), member("api", 1)])
            #expect(sorted.map(\.name) == ["p-api-1", "p-db-1", "p-web-2", "p-web-10"])
            let content = ContainersListModel.content([member("web", 2), member("db", 1)], search: "", filter: .all)
            #expect(content.projects[0].containers.map(\.name) == ["p-db-1", "p-web-2"])
        }

        /// M46, M15: paused and unhealthy say so in the second line; icon colours are stable per name.
        @Test
        func CASE_CTRLIST_50_secondLineAndHue() {
            var c = ContainersSamples.busy[0]
            c.state = .paused
            #expect(ContainersListModel.secondLine(c) == "Paused · \(c.image)")
            c.state = .running; c.health = .unhealthy
            #expect(ContainersListModel.secondLine(c) == "Unhealthy · \(c.image)")
            c.health = .healthy
            #expect(ContainersListModel.secondLine(c) == c.image)
            #expect(OutlineHue.of("shop") == OutlineHue.of("shop"))
            #expect(ContainersListModel.imageHue("postgres:16") == ContainersListModel.imageHue("library/postgres:17"))
        }

        /// M45: folding a project whose member is selected selects the project.
        @Test
        func CASE_CTRLIST_51_foldSelectsParent() async {
            let store = makeListStore()
            await load(store)
            let web = id(store, "shop-web-1")
            await store.send(.selected(.container(web)))
            await store.skipReceivedActions(strict: false)
            await store.send(.groupToggled("shop"))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.selection == .group("shop"))
            #expect(store.state.collapsed == ["shop"])
        }

        /// M34: folds are kept per machine and come back.
        @Test
        func CASE_CTRLIST_52_foldKeptPerMachine() async {
            let store = makeListStore()
            await load(store)
            await store.send(.groupToggled("blog"))
            store.state.$machine.withLock { $0 = "work" }
            await store.send(.machineChanged)
            #expect(store.state.collapsed.isEmpty)
            await store.skipReceivedActions(strict: false)
            store.state.$machine.withLock { $0 = "default" }
            await store.send(.machineChanged)
            #expect(store.state.collapsed == ["blog"])
            store.state.$machine.withLock { $0 = "default" }
        }

        /// M16: a selected project has Info and Logs; its Logs read every member; the project menu's Logs opens that tab.
        @Test
        func CASE_CTRLIST_53_projectLogsReadEveryMember() async {
            let asked = LockIsolated<[String]>([])
            var client = ContainersClient.quiet
            client.list = { _ in ContainersSamples.busy }
            client.logs = { _, id, _ in
                asked.withValue { $0.append(id) }
                return AsyncThrowingStream { $0.yield(LogLine(time: Date(timeIntervalSince1970: 1), text: "hello \(id)")); $0.finish() }
            }
            let store = makeListStore(containers: client)
            await load(store)
            await store.send(.groupLogsTapped("blog"))
            await store.receive(\.openDetail)
            #expect(store.state.selection == .group("blog"))
            #expect(store.state.detail?.tabs == [.info, .logs])
            #expect(store.state.detail?.tab == .logs)
            await store.receive(\.detail.logs.sourcedLines, timeout: .seconds(2))
            let members = store.state.project("blog")!.containers.map(\.id)
            #expect(Set(asked.value) == Set(members))
            let lines = store.state.detail?.logs?.lines ?? []
            #expect(lines.count == members.count)
            #expect(lines.allSatisfy { $0.source != nil })
        }

        /// M16: combined lines go in time order with the service prefix; the service filter shows one service.
        @Test
        func CASE_CTRLIST_54_combinedLinesMergeByTime() {
            var state = LogsFeature.State(machine: "default", project: "shop", members: [LogMember(id: "a", name: "web"), LogMember(id: "b", name: "db")])
            state.append(sourced: [
                SourcedLogLine(source: "web", line: LogLine(time: Date(timeIntervalSince1970: 3), text: "third")),
                SourcedLogLine(source: "db", line: LogLine(time: Date(timeIntervalSince1970: 1), text: "first")),
                SourcedLogLine(source: "web", line: LogLine(time: Date(timeIntervalSince1970: 2), text: "second")),
            ])
            #expect(state.lines.map(\.line.text) == ["first", "second", "third"])
            state.showsTimestamps = false
            #expect(state.exportText(selectionOnly: false) == "db | first\nweb | second\nweb | third")
            state.serviceFilter = "web"
            #expect(state.shownLines.map(\.line.text) == ["second", "third"])
        }

        /// Q2: a selected container removed outside: the detail says "<name> was removed." in place.
        @Test
        func CASE_CTRLIST_55_removedUnderYou() async {
            let containers = LockIsolated(ContainersSamples.busy)
            var client = ContainersClient.quiet
            client.list = { _ in containers.value }
            let store = makeListStore(containers: client)
            await load(store)
            let target = ContainersSamples.busy[0]
            await store.send(.selected(.container(target.id)))
            await store.skipReceivedActions(strict: false)
            containers.withValue { $0.removeAll { $0.id == target.id } }
            await store.send(.refresh)
            await store.receive(\.listLoaded)
            #expect(store.state.removedName == target.name)
            #expect(store.state.detail == nil)
            await store.send(.selected(.container(ContainersSamples.busy[1].id)))
            #expect(store.state.removedName == nil)
        }

        /// M33: the menu's Copy items and Logs, Terminal, Files; Ports and Mounts entries.
        @Test
        func CASE_CTRLIST_56_menuCopyAndTabs() async {
            let host = HostSpy()
            var client = ContainersClient.quiet
            client.list = { _ in ContainersSamples.busy }
            let target = ContainersSamples.busy.first { !$0.ports.isEmpty }!
            client.inspect = { _, _ in ContainerDetails(container: target, env: ["A=1"], restartPolicy: "always") }
            let store = makeListStore(containers: client, host: host)
            await load(store)
            await store.send(.copyTapped(target.id, .name))
            await store.send(.copyTapped(target.id, .image))
            await store.send(.copyTapped(target.id, .runCommand))
            await store.receive(\.copyFinished)
            #expect(host.copied.value.prefix(2) == [target.name, target.image])
            let run = host.copied.value.last ?? ""
            #expect(run.hasPrefix("docker run -d --name \(target.name)"))
            #expect(run.contains("-e A=1") && run.contains("--restart always") && run.hasSuffix(target.image))
            await store.send(.openTabTapped(target.id, .logs))
            await store.receive(\.openDetail)
            #expect(store.state.selection == .container(target.id))
            #expect(store.state.detail?.tab == .logs)
            #expect(!ContainersListModel.portMenuItems(target).isEmpty)
            #expect(ContainersListModel.portMenuItems(target)[0].title.contains(" → "))
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct TargetTests {
        /// M11: empty with docker commands going elsewhere: the not-target variant and its words; Use work switches the context.
        @Test
        func CASE_CTRLIST_57_emptyNotTarget() async {
            let used = LockIsolated<[String]>([])
            var client = ContainersClient.quiet
            client.list = { _ in [] }
            let store = makeListStore(machine: "work", containers: client)
            store.dependencies.contextClient = ContextClient(dockerContexts: { [] }, useDocker: { name in used.withValue { $0.append(name) } },
                                                             kubeContexts: { [] }, useKube: { _ in })
            store.state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            await load(store)
            #expect(store.state.emptyVariant == .notTarget(dockerUses: "default"))
            #expect(ContainersListModel.emptyWords(machine: "work", store.state.emptyVariant).line
                    == "docker commands in Terminal go to default, so docker run won't show up here.")
            #expect(store.state.subtitle == "work · 0 running")
            await store.send(.useForDockerTapped)
            await store.receive(\.useForDockerFinished)
            #expect(used.value == ["colima-work"])
            #expect(store.state.emptyVariant == .target)
            #expect(store.state.toast == "docker commands now go to work.")
            store.state.$dockerTarget.withLock { $0 = nil }
            store.state.$machine.withLock { $0 = "default" }
        }

        /// M02: engine off's Start starts the machine the engine state names; Show work switches the page.
        @Test
        func CASE_CTRLIST_58_engineOffStart() async {
            let started = LockIsolated<[String]>([])
            let store = makeListStore()
            store.dependencies.machinesClient.start = { name in started.withValue { $0.append(name) } }
            store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: "work") }
            await store.send(.engineOff(.startTapped))
            await store.finish()
            #expect(started.value == ["default"])
            await store.send(.engineOff(.showOtherTapped("work")))
            #expect(store.state.machine == "work")
            await store.skipReceivedActions(strict: false)
            store.state.$engine.withLock { $0 = .unknown }
            store.state.$machine.withLock { $0 = "default" }
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct NoFlashTests {
        /// M01: a load from nothing shows Loading only after 300 ms; a quick answer never shows it; the engine-off kind follows the shell.
        @Test
        func CASE_CTRLIST_59_loadingOnlyAfter300ms() async {
            let clock = TestClock()
            let gate = LockIsolated<CheckedContinuation<Void, Never>?>(nil)
            var client = ContainersClient.quiet
            client.list = { _ in await withCheckedContinuation { c in gate.setValue(c) }; return ContainersSamples.busy }
            let store = makeListStore(containers: client, clock: clock)
            await store.send(.onAppear)
            #expect(!store.state.loadingVisible)
            await clock.advance(by: .milliseconds(299))
            #expect(!store.state.loadingVisible)
            await clock.advance(by: .milliseconds(1))
            await store.receive(\.loadingDelayElapsed)
            #expect(store.state.loadingVisible)
            gate.value?.resume()
            await store.receive(\.listLoaded)
            #expect(!store.state.loadingVisible)

            store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
            #expect(store.state.engineOffKind == .stopped(machine: "default", otherRunning: nil))
            store.state.$engine.withLock { $0 = .stopped(machine: "work", otherRunning: nil) }
            #expect(store.state.engineOffKind == nil)
            store.state.$engine.withLock { $0 = .unknown }

        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct UnreachableTests {
        /// M01 (live review): the machine stops under the page; Docker's socket is gone before the shell's poll sees it. The page keeps what
        /// it showed (no error screen) inside the 10 s grace, asks Colima, and shows the stopped state as soon as Colima says so.
        @Test
        func CASE_CTRLIST_60_unreachableWhileStoppingIsQuiet() async {
            let answer = LockIsolated<Result<[Container], DeskError>>(.success(ContainersSamples.busy))
            var client = ContainersClient.quiet
            client.list = { _ in try answer.value.get() }
            let status = LockIsolated<MachineStatus>(.running)
            let clock = TestClock()
            let store = makeListStore(containers: client, clock: clock)
            store.dependencies.machinesClient.list = {
                [Machine(name: "default", status: status.value)]
            }
            store.state.$engine.withLock { $0 = .running(machine: "default") }
            await load(store)
            answer.setValue(.failure(DeskError(.dockerUnreachable, "Cannot reach Docker at docker.sock: no such file")))
            await store.send(.refresh)
            await store.receive(\.listLoaded)
            #expect(store.state.error == nil)
            #expect(!store.state.containers.isEmpty)
            await store.receive(\.unreachableStatusChecked)
            #expect(store.state.error == nil)
            // Colima now says stopped: the stopped state, never the error screen.
            status.setValue(.stopped)
            await store.send(.refresh)
            await store.receive(\.listLoaded)
            await store.receive(\.unreachableStatusChecked)
            await store.receive(\.listLoaded)
            #expect(store.state.error?.code == .machineNotRunning)
            #expect(store.state.engineOffKind == .stopped(machine: "default", otherRunning: nil))
            store.state.$engine.withLock { $0 = .unknown }
            await store.skipInFlightEffects()
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct NewContainerEntryTests {
        /// M17: + / ⌘N / the empty button present New Container on the picked machine; its result selects the new row with the toast,
        /// and Create & Start opens Logs.
        @Test
        func CASE_CTRLIST_61_newContainerEntryAndResult() async {
            let store = makeListStore()
            await load(store)
            await store.send(.menuCommand(ContainersCommands.newContainer))
            await store.receive(\.newContainerTapped)
            #expect(store.state.newContainer?.machine == "default")
            await store.send(.newContainerTapped(image: "alpine:3.20"))
            #expect(store.state.newContainer?.image == "alpine:3.20")
            let made = ContainersSamples.busy.first { $0.composeProject == nil }!
            let target = id(store, made.name)
            await store.send(.newContainer(.presented(.delegate(.finished(containerID: target, started: true)))))
            #expect(store.state.newContainer == nil)
            await store.receive(\.listLoaded)
            #expect(store.state.selection == .container(target))
            #expect(store.state.toast == "Started \(made.name)")
            await store.receive(\.openDetail)
            #expect(store.state.detail?.tab == .logs)
            #expect(ContainersCommands.commands.contains { $0.id == ContainersCommands.newContainer && $0.menu == .file && $0.key == "n" })
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct ShellUnknownTests {
        /// T12 (gate eea0fe3, launch-start-default live): the page's own read says the machine is not running while the shell still says
        /// `.unknown` (start on open is deciding). The page shows nothing: no engine-off state, no error screen; the shell's answer speaks.
        @Test
        func CASE_CTRLIST_62_notRunningWhileShellUnknownShowsNothing() async {
            var client = ContainersClient.quiet
            client.list = { _ in throw DeskError.machineNotRunning("default") }
            let store = makeListStore(containers: client)
            store.state.$engine.withLock { $0 = .unknown }
            await load(store)
            #expect(store.state.error?.code == .machineNotRunning)
            #expect(store.state.engineOffKind == nil)
            #expect(store.state.errorIsQuiet)
            // The shell says starting (start on open): the starting state, never stopped.
            let now = Date(timeIntervalSince1970: 0)
            store.state.$engine.withLock {
                $0 = .starting(machine: "default", progress: OperationProgress(DeskOperation(kind: .start, machine: "default", state: .running, started: now), now: now))
            }
            if case .starting = store.state.engineOffKind {} else { Issue.record("expected starting, got \(String(describing: store.state.engineOffKind))") }
            // The shell says running and the read still says not running while Colima says running (Docker coming up after a
            // start, live gate): still starting (never a blank page, T12), no error screen; the list follows.
            store.state.$engine.withLock { $0 = .running(machine: "default") }
            await store.send(.machineStatusChecked(.running))
            #expect(store.state.engineOffKind == .starting(machine: "default", step: "Starting Docker…", elapsed: nil))
            #expect(store.state.errorIsQuiet)
            // Colima says stopped (a stop under a running engine): the page's own read shows the stop at once.
            await store.send(.machineStatusChecked(.stopped))
            #expect(store.state.engineOffKind == .stopped(machine: "default", otherRunning: nil))
            store.state.$engine.withLock { $0 = .unknown }
        }
    }
}
