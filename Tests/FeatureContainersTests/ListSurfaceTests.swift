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
                          "error", "machine-stopped", "no-machine", "delete-confirm"] {
                #expect(ids.contains("containers.\(state)"), "missing surface \(state)")
            }
        }
    }
}

extension ContainersListTests {
    @Suite struct SurfaceLoadedTests {
        /// m3-rev-2-01: showing a filled surface must not clear it (onAppear reloads only a page that has loaded a machine).
        @Test
        func CASE_CTRLIST_29_filledSurfaceStaysFilledOnShow() async {
            let store = makeListStore(containers: .quiet) { $0 = ContainersSurfaces.baseState(machine: "default") }
            await store.send(.onAppear)
            #expect(store.state.hasLoaded)
            #expect(!store.state.containers.isEmpty)
            #expect(store.state.loadedMachine == "default")
            await store.skipInFlightEffects()
        }
    }
}
