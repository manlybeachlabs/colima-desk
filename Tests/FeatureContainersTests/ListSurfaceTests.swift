import ConcurrencyExtras
import DeskKit
import Foundation
import ComposableArchitecture

import Testing
@testable import FeatureContainers

extension ContainersListTests {
    @Suite struct ListSurfaceTests {
        @Test
        func CASE_CTRLIST_20_surfacesListed() {
            let ids = ContainersSurfaces.surfaces.map(\.id)
            #expect(Set(ids).count == ids.count)
            #expect(ids.allSatisfy { $0.hasPrefix("containers.") || $0.hasPrefix("containers-logs.") })
            for state in ["loading", "empty", "list", "hover", "selected", "group-selected", "collapsed", "search-none", "running", "long-names", "many",
                          "error", "machine-stopped", "machine-stopping", "no-machine", "delete-confirm"] {
                #expect(ids.contains("containers.\(state)"), "missing surface \(state)")
            }
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct SurfaceLoadedTests {
        /// m3-rev-2-01: showing a filled surface must not clear it (onAppear reloads only a page that has loaded a machine).
        @Test
        func CASE_CTRLIST_40_filledSurfaceStaysFilledOnShow() async {
            let store = makeListStore(containers: .quiet) { $0 = ContainersSurfaces.baseState(machine: "default") }
            await store.send(.onAppear)
            #expect(store.state.hasLoaded)
            #expect(!store.state.containers.isEmpty)
            #expect(store.state.loadedMachine == "default")
            await store.skipInFlightEffects()
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct PausedTests {
        private func container(_ state: ContainerState) -> Container {
            ContainersSamples.busy.first { $0.state == state } ?? ContainersSamples.busy[0]
        }

        /// m3-rev-2-02: a paused row offers Resume and Stop, never Start; a running one Stop; a stopped one Start.
        @Test
        func CASE_CTRLIST_41_pausedRowOffersResume() {
            // One fixed state slot (ux A4, M29): Resume on a paused row (Stop is in the menus), Stop on a running one, Start on a stopped one.
            let paused = ContainersListModel.stateAction(container(.paused))
            #expect(paused.action == .unpause && paused.suffix == "resume")
            #expect(ContainersListModel.stateAction(container(.running)).action == .stop)
            #expect(ContainersListModel.stateAction(container(.exited)).action == .start)
        }

        /// m3-rev-2-02: Pause and Resume act on the selected container through the Container menu, and Resume brings a paused one back.
        @Test
        func CASE_CTRLIST_42_pauseAndResumeFromTheMenu() async {
            let store = makeListStore()
            await load(store)
            let proxy = id(store, "metrics-proxy-1")
            #expect(store.state.container(proxy)?.state == .paused)
            await store.send(.selected(.container(proxy)))
            await store.skipReceivedActions(strict: false)
            await store.send(.menuCommand(ContainersCommands.pause))   // not running: nothing happens
            await store.send(.menuCommand(ContainersCommands.unpause))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.container(proxy)?.state == .running)
            await store.send(.menuCommand(ContainersCommands.pause))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.container(proxy)?.state == .paused)
        }

        /// m3-rev-2-02: an action that fails says what to do next, as `cdesk` does.
        @Test
        func CASE_CTRLIST_43_failedActionToastShowsTheRecovery() async {
            var client = ContainersClient.quiet
            client.start = { _, _ in throw DeskError(.commandFailed, "cannot start a paused container, try unpause instead", recovery: "Unpause the container first") }
            client.list = { _ in ContainersSamples.busy }
            let store = makeListStore(containers: client)
            await load(store)
            let id = ContainersSamples.busy[0].id
            await store.send(.containerAction(id: id, .start)) { $0.busy[id] = .start }
            await store.receive(\.actionFailed)
            #expect(store.state.toast == "cannot start a paused container, try unpause instead. Unpause the container first")
            await store.skipReceivedActions(strict: false)
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct DetailThroughListTests {
        /// m3-rev-2-03: S45 through the list. A stopped container's Stats tab says it is not running and asks for no readings; it asks when the
        /// container runs again, and goes back to the note when it stops.
        @Test
        func S45_notRunningThroughTheList() async {
            let asked = LockIsolated(0)
            let store = makeListStore()
            store.dependencies.statsClient.container = { _, _ in
                asked.withValue { $0 += 1 }
                return AsyncThrowingStream { _ in }
            }
            await load(store)
            let web = id(store, "shop-web-1")
            let stopped = store.state.containers.first { $0.state == .exited }!
            await store.send(.selected(.container(stopped.id)))
            await store.skipReceivedActions(strict: false)
            await store.send(.detail(.tabSelected(.stats)))
            await store.send(.detail(.stats(.onAppear)))
            #expect(store.state.detail?.stats?.phase == .notRunning)
            #expect(asked.value == 0)
            await store.send(.detail(.stats(.retry)))
            #expect(store.state.detail?.stats?.phase == .notRunning)
            #expect(asked.value == 0)
            // A running container streams; when the list says it stopped, the tab moves to the note and the stream ends.
            await store.send(.selected(.container(web)))
            await store.skipReceivedActions(strict: false)
            await store.send(.detail(.tabSelected(.stats)))
            await store.send(.detail(.stats(.onAppear)))
            #expect(store.state.detail?.stats?.phase == .loading)
            #expect(asked.value == 1)
            var exited = store.state.container(web)!
            exited.state = .exited
            await store.send(.detail(.containerReloaded(exited)))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.detail?.stats?.phase == .notRunning)
            // And back to running: the open Stats tab starts again.
            await store.send(.detail(.containerReloaded(store.state.container(web)!)))
            await store.skipReceivedActions(strict: false)
            #expect(asked.value == 2)
            await store.send(.detail(.stats(.onDisappear)))
        }

        /// m3-rev-2-04: the three tabs carry the container's name, from the list row.
        @Test
        func S30_tabsCarryTheContainerName() async {
            let store = makeListStore()
            await load(store)
            let web = id(store, "shop-web-1")
            await store.send(.selected(.container(web)))
            await store.skipReceivedActions(strict: false)
            #expect(store.state.detail?.logs?.containerName == "shop-web-1")
            #expect(store.state.detail?.files?.containerName == "shop-web-1")
            #expect(store.state.detail?.stats?.target == .container(id: web, name: "shop-web-1"))
            // Save Logs suggests <name>.log and says so.
            let saved = LockIsolated<[String]>([])
            store.dependencies.logFileClient.save = { name, _ in saved.withValue { $0.append(name) }; return name }
            await store.send(.detail(.tabSelected(.logs)))
            await store.send(.detail(.logs(.savePressed)))
            await store.skipReceivedActions(strict: false)
            #expect(saved.value == ["shop-web-1.log"])
            #expect(store.state.detail?.logs?.toast == "Saved shop-web-1.log")
        }
    }
}

extension ContainersListTests {
    @MainActor @Suite struct NoMachineTests {
        private func store(_ error: DeskError?) -> TestStoreOf<ContainersFeature> {
            let store = makeListStore(machine: nil) { _ in }
            store.dependencies.machinesClient.list = { if let error { throw error }; return [] }
            return store
        }

        /// m3-rev-2-08: a machine on its way down says "Stopping…", not "stopped".
        @Test
        func CASE_CTRLIST_46_stoppingMachineSaysStopping() async {
            for (status, stopping) in [(MachineStatus.stopping, true), (.stopped, false)] {
                let store = makeListStore(machine: "work")
                store.dependencies.machinesClient.list = { [Machine(name: "work", status: status, cpus: 2, memoryBytes: 4 << 30, diskBytes: 60 << 30)] }
                await load(store)
                await store.receive(\.machineStatusChecked)
                #expect(store.state.machineStopped && store.state.machineStopping == stopping)
            }
        }

        /// m3-rev-2-07: with no machine the page asks Colima why and keeps the answer (Colima missing, Colima failing), Try Again re-asks.
        @Test
        func CASE_CTRLIST_44_noMachineSaysWhy() async {
            let missing = store(.colimaNotInstalled)
            await missing.send(.onAppear)
            await missing.receive(\.machinesChecked)
            #expect(missing.state.machinesError == .colimaNotInstalled)
            let failing = DeskError(.commandFailed, "fake colima fails every command (scenario error)", recovery: "Run colima list in a terminal for the full output")
            let broken = store(failing)
            await broken.send(.onAppear)
            await broken.receive(\.machinesChecked)
            #expect(broken.state.machinesError == failing)
            // Colima answers with no machine: no error, the plain "No machine" notice.
            let fine = store(nil)
            await fine.send(.onAppear)
            await fine.receive(\.machinesChecked)
            #expect(fine.state.machinesError == nil)
        }

        @Test
        func CASE_CTRLIST_45_noMachineSurfacesExist() {
            let ids = ContainersSurfaces.surfaces.map(\.id)
            #expect(ids.contains("containers.no-colima") && ids.contains("containers.machines-error"))
        }
    }
}
