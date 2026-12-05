import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

// Guards of the Containers fix round (review a-rev-2).

extension ContainersListTests {
    @MainActor @Suite struct FixRoundTests {
        /// a-rev-2-01: choosing another container on the Logs tab stops the old stream and opens the tab for the new container.
        @Test
        func CASE_CTRLIST_21_switchKeepsTabAndStopsOldStreams() async {
            let ended = LockIsolated<[String]>([])
            let opened = LockIsolated<[String]>([])
            var client = ContainersClient.quiet
            client.list = { _ in ContainersSamples.busy }
            client.logs = { _, id, _ in
                opened.withValue { $0.append(id) }
                return AsyncThrowingStream { continuation in
                    continuation.yield(LogLine(text: "line of \(id)"))
                    continuation.onTermination = { _ in ended.withValue { $0.append(id) } }
                }
            }
            let store = makeListStore(containers: client)
            await load(store)
            let a = ContainersSamples.busy[0].id, b = ContainersSamples.busy[1].id
            await store.send(.selected(.container(a)))
            await store.receive(\.openDetail)
            await store.skipReceivedActions(strict: false)
            await store.send(.detail(.tabSelected(.logs)))
            await store.send(.detail(.logs(.onAppear)))
            await store.receive(\.detail.logs.lines)
            #expect(store.state.detail?.logs?.lines.map(\.line.text) == ["line of \(a)"])
            await store.send(.selected(.container(b)))
            await store.receive(\.openDetail)
            // The tab stays, the state is the new container's, and the old stream is cancelled.
            #expect(store.state.detail?.tab == .logs)
            #expect(store.state.detail?.logs?.containerID == b)
            #expect(store.state.detail?.logs?.lines.isEmpty == true)
            // The kept tab starts for the new container (its view stays on screen, so it does not appear again).
            await store.receive(\.detail.logs.onAppear)
            await store.receive(\.detail.logs.lines)
            await store.skipReceivedActions(strict: false)
            #expect(store.state.detail?.logs?.lines.map(\.line.text) == ["line of \(b)"])
            #expect(ended.value.contains(a))
            #expect(!ended.value.contains(b))
            await store.send(.detail(.logs(.onDisappear)))
        }

        /// a-rev-2-09: the list follows changes made outside the app; a burst of events reloads once.
        @Test
        func CASE_CTRLIST_22_eventsReloadCoalesced() async {
            let clock = TestClock()
            let lists = LockIsolated(0)
            var client = ContainersClient.quiet
            client.list = { _ in lists.withValue { $0 += 1 }; return ContainersSamples.busy }
            client.events = { _ in
                AsyncThrowingStream { continuation in
                    for _ in 0..<3 { continuation.yield(ContainerEvent(action: "die", id: "x", time: Date())) }
                }
            }
            let store = makeListStore(containers: client, clock: clock)
            await store.send(.onAppear)
            await clock.advance(by: .milliseconds(1))
            await store.receive(\.listLoaded)
            #expect(lists.value == 1)
            await store.send(.eventsStarted)
            await store.receive(\.eventReceived)
            await store.receive(\.eventReceived)
            await store.receive(\.eventReceived)
            await clock.advance(by: ContainersFeature.eventsCoalesce)
            await store.receive(\.eventsReloadDue)
            await store.receive(\.listLoaded)
            #expect(lists.value == 2)
            // Hiding the page stops following.
            await store.send(.eventsStopped)
        }

        /// m2-launch: the machine stops under the app, so the event stream ends; the list is read again (one implementation with
        /// CASE-CTRLIST-30: at once when the stream ends) and shows what the backend now knows (here the machine is not running),
        /// instead of staying on the old rows.
        @Test
        func CASE_CTRLIST_31_streamEndReloadsTheList() async {
            let clock = TestClock()
            let lists = LockIsolated(0)
            var client = ContainersClient.quiet
            client.list = { _ in
                lists.withValue { $0 += 1 }
                if lists.value > 1 { throw DeskError.machineNotRunning("default") }
                return ContainersSamples.busy
            }
            client.events = { _ in AsyncThrowingStream { $0.finish() } }
            let store = makeListStore(containers: client, clock: clock)
            await store.send(.onAppear)
            await clock.advance(by: .milliseconds(1))
            await store.receive(\.listLoaded)
            await store.send(.eventsStarted)
            await store.receive(\.eventsReloadDue)
            await store.receive(\.listLoaded)
            #expect(store.state.machineStopped && store.state.containers.isEmpty)
            await store.send(.eventsStopped)
        }

        /// a-rev-2-10: the Logs menu items reach the Logs tab only while it is open.
        @Test
        func CASE_CTRLIST_23_logsMenuRouting() async {
            let store = makeListStore()
            store.dependencies.logFileClient.save = { _, _ in nil }
            await load(store)
            await store.send(.selected(.container(id(store, "shop-web-1"))))
            await store.receive(\.openDetail)
            await store.skipReceivedActions(strict: false)
            // On the Info tab the Logs items do nothing, and Find searches the list.
            for id in ["logs-next", "logs-previous", "logs-save", "logs-clear", "logs-find"] { await store.send(.menuCommand(id)) }
            await store.send(.detail(.tabSelected(.logs)))
            let routes: [(String, LogsFeature.Action)] = [("logs-find", .focusSearch), ("logs-next", .nextMatch), ("logs-previous", .previousMatch),
                                                          ("logs-save", .savePressed), ("logs-clear", .clearPressed)]
            for (id, action) in routes {
                await store.send(.menuCommand(id))
                await store.receive(.detail(.logs(action)))
            }
            await store.send(.menuCommand(ContainersCommands.find))
            await store.receive(.detail(.logs(.focusSearch)))
        }

        /// a-rev-2-03: Terminal tab (S36-S39 rewritten to the DeskTerminal pane).
        @Test
        func CASE_CTRLIST_24_terminalTab() async {
            let running = ContainersSamples.busy.first { $0.state.isRunning }!
            let stopped = ContainersSamples.busy.first { !$0.state.isRunning }!
            #expect(ContainersListModel.terminalShell == ["/bin/sh"])
            #expect(ContainersListModel.terminalNote(running) == nil)
            #expect(ContainersListModel.terminalNote(stopped) == "Start the container first")
            // Try Again asks the list to reload; the list does.
            let store = makeListStore()
            await load(store)
            await store.send(.selected(.container(id(store, "shop-web-1"))))
            await store.receive(\.openDetail)
            await store.skipReceivedActions(strict: false)
            await store.send(.detail(.terminalRetryTapped))
            await store.receive(\.detail.delegate)
            await store.receive(\.refresh)
            await store.receive(\.listLoaded)
        }

        /// a-rev-2-06, -08: row size, and the service name inside a Compose group.
        @Test
        func CASE_CTRLIST_25_rowMetricsAndGroupNames() {
            #expect(ContainerRowMetrics.rowHeight == 48 && ContainerRowMetrics.tile == 28)
            let groups = ComposeProject.group(ContainersSamples.busy).projects
            for project in groups {
                for container in project.containers {
                    let name = ContainersListModel.groupRowName(container, in: project)
                    #expect(!name.hasPrefix(project.name + "-") || container.composeService == nil, "\(name)")
                }
            }
            let long = ComposeProject.group(ContainersSamples.longNames).projects
            for project in long {
                let names = project.containers.map { ContainersListModel.groupRowName($0, in: project) }
                #expect(Set(names).count == names.count, "rows of one group read differently: \(names)")
            }
        }

        /// a-rev-2-11: no Containers chord is a macOS default (Option-Command-D is Show/Hide Dock).
        @Test
        func CASE_CTRLIST_26_noReservedChords() {
            for command in ContainersCommands.commands {
                let chord = Set(command.modifiers).sorted() == ["command", "option"] && command.key == "d"
                #expect(!chord, "\(command.title) is on Option-Command-D")
            }
            let keyed = ContainersCommands.commands.map { ($0.key ?? "") + $0.modifiers.sorted().joined() }
            #expect(Set(keyed).count == keyed.count)
        }

        /// a-rev-2-04: the Logs states are registered as surfaces.
        @Test
        func CASE_CTRLIST_27_logsSurfacesRegistered() {
            let ids = Set(ContainersSurfaces.surfaces.map(\.id))
            for surface in LogsSurfaces.surfaces { #expect(ids.contains(surface.id), "\(surface.id) is not registered") }
            #expect(!LogsSurfaces.surfaces.isEmpty)
        }

        /// M2: back on the page, the list reloads (the machine can stop while the page is hidden); the list shows meanwhile.
        @Test
        func CASE_CTRLIST_28_returningToThePageReloads() async {
            let lists = LockIsolated(0)
            let stopped = LockIsolated(false)
            var client = ContainersClient.quiet
            client.list = { _ in
                lists.withValue { $0 += 1 }
                if stopped.value { throw DeskError(.machineNotRunning, "Machine default is not running.") }
                return ContainersSamples.busy
            }
            let store = makeListStore(containers: client)
            await load(store)
            #expect(store.state.containers.count == ContainersSamples.busy.count)
            stopped.setValue(true)
            await store.send(.eventsStopped)
            await store.send(.onAppear)
            #expect(!store.state.containers.isEmpty)
            await store.receive(\.listLoaded)
            #expect(lists.value == 2)
            #expect(store.state.machineStopped)
            #expect(store.state.containers.isEmpty)
        }

        /// M2: the selected machine changed while the page was hidden (no view to notice): the page shows the new machine's list.
        @Test
        func CASE_CTRLIST_29_machineChangedWhileHidden() async {
            let asked = LockIsolated<[String]>([])
            var client = ContainersClient.quiet
            client.list = { machine in
                asked.withValue { $0.append(machine) }
                return machine == "default" ? ContainersSamples.busy : []
            }
            let store = makeListStore(containers: client)
            await load(store)
            #expect(!store.state.containers.isEmpty)
            store.state.$machine.withLock { $0 = "work" }
            await store.send(.onAppear)
            await store.receive(\.listLoaded)
            #expect(asked.value == ["default", "work"])
            #expect(store.state.containers.isEmpty)
            #expect(store.state.loadedMachine == "work")
        }

        /// M2: the events stream ends because the machine stopped: the list reloads at once and shows the stopped notice; the page
        /// reloads again before it reconnects, so the list is back when the machine runs again.
        @Test
        func CASE_CTRLIST_30_streamEndReloads() async {
            let clock = TestClock()
            let running = LockIsolated(true)
            var client = ContainersClient.quiet
            client.list = { _ in
                if !running.value { throw DeskError(.machineNotRunning, "Machine default is not running.") }
                return ContainersSamples.busy
            }
            client.events = { _ in
                AsyncThrowingStream { continuation in continuation.finish(throwing: DeskError(.commandFailed, "stream closed")) }
            }
            let store = makeListStore(containers: client, clock: clock)
            await store.send(.onAppear)
            await clock.advance(by: .milliseconds(1))
            await store.receive(\.listLoaded)
            running.setValue(false)
            await store.send(.eventsStarted)
            await store.receive(\.eventsReloadDue)
            await store.receive(\.listLoaded)
            #expect(store.state.machineStopped)
            running.setValue(true)
            await clock.advance(by: .seconds(5))
            await store.receive(\.eventsReloadDue)
            await store.receive(\.listLoaded)
            #expect(!store.state.machineStopped)
            #expect(!store.state.containers.isEmpty)
            await store.send(.eventsStopped)
        }
    }
}
