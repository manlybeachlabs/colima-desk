import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

extension ContainersListTests {
    @MainActor @Suite struct ListActionTests {
        @Test
        func CASE_CTRLIST_09_stopStart() async {
            let store = makeListStore()
            await load(store)
            let web = id(store, "shop-web-1")
            await store.send(.containerAction(id: web, .stop)) { $0.busy[web] = .stop }
            await store.receive(\.actionSucceeded) { $0.busy = [:] }
            await store.receive(\.listLoaded)
            #expect(store.state.container(web)?.state == .exited)
            #expect(store.state.subtitle == "default · 13 running")
            await store.send(.containerAction(id: web, .start)) { $0.busy[web] = .start }
            await store.receive(\.actionSucceeded) { $0.busy = [:] }
            await store.receive(\.listLoaded)
            #expect(store.state.container(web)?.state == .running)
            // Restart from the menu command acts on the selection.
            await store.send(.selected(.container(web)))
            await store.skipReceivedActions(strict: false)
            await store.send(.menuCommand(ContainersCommands.restart))
            await store.receive(\.containerAction)
            await store.receive(\.actionSucceeded)
            await store.receive(\.listLoaded)
            #expect(store.state.container(web)?.state == .running)
            await store.skipReceivedActions(strict: false)
        }

        @Test

        func CASE_CTRLIST_10_openPort() async {
            let host = HostSpy()
            let store = makeListStore(host: host)
            await load(store)
            await store.send(.openPortTapped(id(store, "shop-web-1")))
            await store.send(.openPortTapped(id(store, "shop-db-1")))
            await store.send(.openPortTapped("not-there"))
            #expect(host.opened.value == [URL(string: "http://localhost:8080")!])
        }

        @Test

        func CASE_CTRLIST_11_deleteConfirm() async {
            let store = makeListStore()
            await load(store)
            let web = id(store, "shop-web-1"), next = id(store, "shop-worker-1")   // members in service order: web, then worker
            await store.send(.selected(.container(web)))
            await store.skipReceivedActions(strict: false)
            await store.send(.deleteSelectedTapped) { $0.deleteTarget = .container(id: web, name: "shop-web-1", running: true) }
            #expect(store.state.deleteTarget?.title == "Delete shop-web-1?")
            await store.send(.deleteCancelled) { $0.deleteTarget = nil }
            #expect(store.state.containers.count == 20)
            await store.send(.deleteTapped(.container(web))) { $0.deleteTarget = .container(id: web, name: "shop-web-1", running: true) }
            await store.send(.deleteConfirmed) {
                $0.deleteTarget = nil
                $0.selection = .container(next)
                $0.busy[web] = .stop
            }
            await store.receive(\.actionSucceeded) { $0.busy = [:] }
            await store.receive(\.listLoaded)
            #expect(store.state.containers.count == 19)
            #expect(store.state.container(web) == nil)
            // Nothing selected: Command-Delete does nothing.
            await store.send(.selected(nil))
            await store.send(.deleteSelectedTapped)
            #expect(store.state.deleteTarget == nil)
            await store.skipReceivedActions(strict: false)
        }

        @Test

        func CASE_CTRLIST_12_copyID() async {
            let host = HostSpy()
            let store = makeListStore(host: host)
            await load(store)
            let web = id(store, "shop-web-1")
            await store.send(.copyIDTapped(web)) { $0.toast = "Copied" }
            await store.receive(\.toastDismissed) { $0.toast = nil }
            #expect(host.copied.value == [web])
            #expect(web.count == 64)
        }

        @Test

        func CASE_CTRLIST_13_groupActions() async {
            let store = makeListStore()
            await load(store)
            // One projectAction call for the group, a result toast after it.
            await store.send(.groupAction("blog", .stop))
            #expect(store.state.busy.count == 3)
            await store.receive(\.groupFinished)
            #expect(store.state.busy.isEmpty)
            #expect(store.state.toast == "blog: 3 stopped")
            await store.receive(\.listLoaded)
            #expect(store.state.project("blog")?.runningCount == 0)
            await store.send(.groupAction("blog", .start))
            #expect(store.state.busy.count == 4)
            await store.receive(\.groupFinished)
            #expect(store.state.toast == "blog: 4 started")
            await store.receive(\.listLoaded)
            #expect(store.state.project("blog")?.runningCount == 4)
            await store.send(.groupAction("nope", .stop))
            await store.send(.selected(.group("blog")))
            await store.skipReceivedActions(strict: false)
            // Delete Group goes through removeProject.
            await store.send(.deleteTapped(.group("blog")))
            #expect(store.state.deleteTarget?.title == "Delete blog and its 4 containers?")
            await store.send(.deleteConfirmed) { $0.selection = .group("metrics") }
            await store.receive(\.groupFinished)
            #expect(store.state.toast == "blog: 4 deleted")
            await store.receive(\.listLoaded)
            #expect(store.state.containers.count == 16)
            #expect(store.state.project("blog") == nil)
            await store.skipReceivedActions(strict: false)
        }

        @Test

        func CASE_CTRLIST_13_groupActionMemberFails() async {
            let world = World(scenario: .busy20, delay: .zero)
            let base = ContainersClient.fake(world)
            var client = base
            // Every member's stop fails: the group answers per member, the toast says how many failed and why.
            client.projectAction = { machine, project, action in
                let members = try await base.list(machine).filter { $0.composeProject == project }
                return try await ComposeProjectPlan.run(action, project: project, members: members) { _, _ in
                    throw DeskError(.commandFailed, "Stop failed on purpose")
                }
            }
            let store = makeListStore(containers: client)
            await load(store)
            await store.send(.groupAction("blog", .stop))
            await store.receive(\.groupFinished)
            #expect(store.state.busy.isEmpty)
            #expect(store.state.toast == "blog: 3 of 4 failed: Stop failed on purpose")
            await store.receive(\.listLoaded)
            #expect(store.state.project("blog")?.runningCount == 3)
            await store.skipReceivedActions(strict: false)
        }

        @Test

        func CASE_CTRLIST_16_actionFails() async {
            let world = World(scenario: .busy20, delay: .zero)
            var client = ContainersClient.fake(world)
            client.stop = { _, _ in throw DeskError(.commandFailed, "Stop failed on purpose") }
            let store = makeListStore(containers: client)
            await load(store)
            let web = id(store, "shop-web-1")
            await store.send(.containerAction(id: web, .stop)) { $0.busy[web] = .stop }
            await store.receive(\.actionFailed) {
                $0.busy = [:]
                $0.toast = "Stop failed on purpose"
            }
            await store.receive(\.listLoaded)
            #expect(store.state.container(web)?.state == .running)
            await store.skipReceivedActions(strict: false)
        }
    }
}
