import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

extension ContainersListTests {
    @MainActor @Suite struct ListLoadTests {
        @Test
        func CASE_CTRLIST_01_loadsList() async {
            let store = makeListStore()
            await store.send(.onAppear) { $0.isLoading = true }
            await store.receive(\.listLoaded) {
                $0.isLoading = false
                $0.hasLoaded = true
            }
            #expect(store.state.containers.count == 20)
            #expect(store.state.subtitle == "default · 14 running")
            #expect(store.state.error == nil)
            // A second appear does not load again.
            await store.send(.onAppear)
        }

        @Test

        func CASE_CTRLIST_15_states() async {
            // No machine: nothing loads, the no-machine state shows.
            let none = makeListStore(machine: nil)
            await none.send(.onAppear)
            #expect(none.state.isLoading == false)
            #expect(none.state.hasLoaded == false)

            // A machine with no containers.
            var none2 = ContainersClient()
            none2.list = { _ in [] }
            let empty = makeListStore(containers: none2)
            await load(empty)
            #expect(empty.state.hasLoaded && empty.state.containers.isEmpty && empty.state.error == nil)
            #expect(empty.state.subtitle == "default · 0 running")

            // A stopped machine.
            let stopped = makeListStore(machine: "work")
            await load(stopped)
            #expect(stopped.state.machineStopped)

            // Every call fails, Try Again loads again.
            let failing = makeListStore(.error)
            await load(failing)
            #expect(failing.state.error?.code == .commandFailed)
            #expect(failing.state.subtitle == nil)
            await failing.send(.refresh) { $0.isLoading = true }
            await failing.receive(\.listLoaded)
            #expect(failing.state.error != nil)

            // A machine switch clears the page and loads the new machine.
            let switching = makeListStore()
            await load(switching)
            switching.state.$machine.withLock { $0 = "work" }
            await switching.send(.machineChanged) {
                $0.containers = []
                $0.hasLoaded = false
                $0.isLoading = true
            }
            await switching.receive(\.listLoaded)
            #expect(switching.state.machineStopped)
        }
    }

    @MainActor @Suite struct ListTests {
        @Test
        func CASE_CTRLIST_03_foldGroup() async {
            let store = makeListStore()
            await load(store)
            let shopWeb = id(store, "shop-web-1")
            #expect(store.state.visibleOrder.contains(.container(shopWeb)))
            await store.send(.groupToggled("shop")) { $0.collapsed = ["shop"] }
            #expect(!store.state.visibleOrder.contains(.container(shopWeb)))
            #expect(store.state.visibleOrder.contains(.group("shop")))
            await store.send(.groupToggled("shop")) { $0.collapsed = [] }
            #expect(store.state.visibleOrder.contains(.container(shopWeb)))
        }

        @Test

        func CASE_CTRLIST_07_selectShowsDetail() async {
            let store = makeListStore()
            await load(store)
            let db = id(store, "shop-db-1")
            await store.send(.selected(.container(db))) {
                $0.selection = .container(db)
            }
            // The old detail is dropped first (its effects stop); the new one opens in the next step.
            #expect(store.state.detail == nil)
            await store.receive(\.openDetail)
            #expect(store.state.detail?.info.target == .container(db))
            #expect(store.state.detail?.tab == .info)
            await store.receive(\.detail.info.onAppear) { $0.detail?.info.isLoading = true }
            await store.receive(\.detail.info.detailsLoaded)
            #expect(store.state.detail?.tab == .info)
            #expect(store.state.detail?.info.details?.container.name == "shop-db-1")
            // Selecting nothing closes the detail.
            await store.send(.selected(nil)) {
                $0.selection = nil
                $0.detail = nil
            }
        }

        @Test

        func CASE_CTRLIST_08_arrowsMove() async {
            let store = makeListStore()
            await load(store)
            await store.send(.moveSelection(1)) { $0.selection = .group("blog") }
            await store.send(.moveSelection(-1)) { $0.selection = .group("blog") }
            // Members in service order (ux A4, M44): backup first.
            await store.send(.moveSelection(1)) { $0.selection = .container(id(store, "blog-backup-1")) }
            let order = store.state.visibleOrder
            #expect(ContainersListModel.move(order.last, by: 1, in: order) == order.last)
            #expect(ContainersListModel.move(nil, by: -1, in: order) == order.last)
            #expect(ContainersListModel.move(nil, by: 1, in: []) == nil)
            // A folded group is skipped as one row.
            await store.send(.groupToggled("blog"))
            await store.send(.selected(.group("blog")))
            await store.send(.moveSelection(1)) { $0.selection = .group("metrics") }
        }

        @Test

        func CASE_CTRLIST_14_findFocus() async {
            let store = makeListStore()
            await store.send(.findTapped) { $0.isSearchFocused = true }
            await store.send(.searchFocusChanged(false)) { $0.isSearchFocused = false }
            await store.send(.menuCommand(ContainersCommands.find))
            await store.receive(\.findTapped) { $0.isSearchFocused = true }
            await store.send(.searchChanged("web")) { $0.search = "web" }
            await store.send(.filterChanged(.running)) { $0.filter = .running }
            let ids = ContainersCommands.commands.map(\.id)
            #expect(ids.contains(ContainersCommands.find) && ids.contains(ContainersCommands.delete))
            #expect(Set(ids).count == ids.count)
        }
    }
}
