import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

/// Owner's last notes (T2): the active rows first, everything inactive under one folded header at the end.
@MainActor
struct InactiveFoldTests {
    /// Running and paused containers and projects with something running come first; stopped containers, projects with nothing running
    /// and Kubernetes' own `k8s_*` containers (running or not) go in the fold; it is folded at first, and the arrow keys skip it.
    @Test func CASE_CTRLIST_73_activeFirstInactiveFolded() async {
        let store = makeListStore(.k8sOn)
        await load(store)
        let content = store.state.content
        #expect(content.loose.map(\.name) == ["cache", "dev-ubuntu", "docs"])
        #expect(content.inactiveLoose.filter { !ContainersListModel.isKubernetes($0) }.map(\.name) == ["hello-alpine", "scratch-node", "temp-alpine"])
        #expect(content.inactiveLoose.filter(ContainersListModel.isKubernetes).count == 6)
        #expect(content.inactiveLoose.prefix(3).map(\.name) == ["hello-alpine", "scratch-node", "temp-alpine"])   // the person's own first
        #expect(content.inactiveLoose.contains { $0.name.hasPrefix("k8s_coredns") && $0.state.isRunning })
        #expect(content.inactiveCount == 9)
        #expect(!store.state.inactiveOpen && !store.state.inactiveShown)
        #expect(store.state.visibleOrder.count == 3)
        #expect(ContainersListModel.inactiveTitle == "Stopped")

        // A project with nothing running sits in the fold, folded itself; one press on its arrow opens it.
        var stopped = ContainersSamples.busy
        for index in stopped.indices where stopped[index].composeProject == "blog" { stopped[index].state = .exited }
        let split = ContainersListModel.content(stopped, search: "", filter: .all)
        #expect(split.projects.map(\.name) == ["metrics", "shop"])
        #expect(split.inactiveProjects.map(\.name) == ["blog"])
        #expect(!ContainersListModel.isOpen("blog", inactive: true, collapsed: []))
        #expect(ContainersListModel.isOpen("blog", inactive: true, collapsed: ["+blog"]))
        let order = ContainersListModel.visibleOrder(split, collapsed: [], inactiveShown: true)
        #expect(order.contains(.group("blog")) && !order.contains(.container(stopped.first { $0.name == "blog-mysql-1" }!.id)))
    }

    /// One press on the header shows the rows, another folds them (the selection inside goes); the choice is kept in the app's settings
    /// and read again by the next page (a relaunch).
    @Test func CASE_CTRLIST_74_foldRemembered() async throws {
        let defaults = try #require(UserDefaults(suiteName: NSTemporaryDirectory() + "fold-\(UUID().uuidString)"))
        let store = makeListStore(.busy20, appStorage: defaults)
        await load(store)
        await store.send(.inactiveFoldToggled) { $0.inactiveOpen = true }
        #expect(defaults.bool(forKey: ContainersFeature.inactiveOpenKey))
        #expect(store.state.visibleOrder.count == 3 + 20)
        let hello = id(store, "hello-alpine")
        await store.send(.selected(.container(hello)))
        await store.skipReceivedActions(strict: false)
        await store.send(.inactiveFoldToggled)
        #expect(!store.state.inactiveOpen && store.state.selection == nil && store.state.detail == nil)
        #expect(!defaults.bool(forKey: ContainersFeature.inactiveOpenKey))
        await store.send(.inactiveFoldToggled)

        // A relaunch: a new page over the same settings opens with the fold open.
        let again = makeListStore(.busy20, appStorage: defaults)
        await load(again)
        #expect(again.state.inactiveOpen && again.state.inactiveShown)
    }

    /// A search shows its matches inside the fold (the fold opens while the search has words, and the header's press does nothing then);
    /// the Stopped filter shows them too. The person's choice is untouched.
    @Test func CASE_CTRLIST_75_searchOpensTheFold() async {
        let store = makeListStore(.busy20)
        await load(store)
        await store.send(.searchChanged("alpine"))
        #expect(store.state.inactiveForced && store.state.inactiveShown && !store.state.inactiveOpen)
        #expect(store.state.content.inactiveLoose.map(\.name) == ["hello-alpine", "scratch-node", "temp-alpine"])
        #expect(store.state.visibleOrder.contains(.container(id(store, "hello-alpine"))))
        await store.send(.inactiveFoldToggled)
        #expect(!store.state.inactiveOpen)
        await store.send(.searchChanged(""))
        #expect(!store.state.inactiveShown)
        await store.send(.filterChanged(.stopped))
        #expect(store.state.inactiveShown)
    }
}
