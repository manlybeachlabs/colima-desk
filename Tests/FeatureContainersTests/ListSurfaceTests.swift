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
