import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

extension ContainersListTests {
    @MainActor @Suite struct InfoTests {
        @Test
        func CASE_CTRLIST_17_tabs() async {
            let store = TestStore(initialState: DetailFeature.State(machine: "default", target: .container("abc"))) { DetailFeature() }
            #expect(store.state.tabs == [.info, .stats, .logs, .terminal, .files])
            await store.send(.tabSelected(.logs)) { $0.tab = .logs }
            await store.send(.tabSelected(.files)) { $0.tab = .files }

            let project = ComposeProject(name: "shop", containers: [])
            let group = TestStore(initialState: DetailFeature.State(machine: "default", target: .group(project), tab: .logs)) { DetailFeature() }
            // ux A4 (M16): a project has Info and Logs (its members' lines together).
            #expect(group.state.tabs == [.info, .logs])
            #expect(group.state.tab == .logs)
            #expect(group.state.logs != nil)
            await group.send(.tabSelected(.stats))
            #expect(group.state.tab == .logs)
        }

        @Test

        func CASE_CTRLIST_18_containerInfo() async {
            let world = World(scenario: .busy20, delay: .zero)
            let host = HostSpy()
            let list = try? await world.clients.containers.list("default")
            let db = list?.first { $0.name == "shop-db-1" }?.id ?? ""
            let store = TestStore(initialState: InfoFeature.State(machine: "default", target: .container(db))) { InfoFeature() } withDependencies: {
                world.clients.install(into: &$0)
                $0.hostClient = host.client
            }
            store.exhaustivity = .off(showSkippedAssertions: false)
            await store.send(.onAppear) { $0.isLoading = true }
            await store.receive(\.detailsLoaded) { $0.isLoading = false }
            let details = store.state.details
            #expect(details?.container.image == "postgres:16")
            #expect(details?.container.health == .healthy)
            #expect(details?.container.mounts.first?.destination == "/var/lib/postgresql/data")
            #expect(details?.command.isEmpty == false)
            // Loaded once: a second appear does not load again.
            await store.send(.onAppear)
            await store.send(.copy("postgres:16"))
            await store.finish()
            #expect(host.copied.value == ["postgres:16"])

            // A failing inspect shows the error; Try Again loads again.
            let failing = TestStore(initialState: InfoFeature.State(machine: "default", target: .container("gone"))) { InfoFeature() } withDependencies: {
                world.clients.install(into: &$0)
            }
            failing.exhaustivity = .off(showSkippedAssertions: false)
            await failing.send(.onAppear)
            await failing.receive(\.detailsLoaded)
            #expect(failing.state.error?.code == .containerNotFound)
            await failing.send(.reload) { $0.error = nil; $0.isLoading = true }
            await failing.receive(\.detailsLoaded)
        }

        @Test

        func CASE_CTRLIST_19_groupInfo() async {
            let host = HostSpy()
            let members = ContainersSamples.busy.filter { $0.composeProject == "shop" }
            let project = ComposeProject(name: "shop", containers: members, workingDir: "~/code/shop")
            let store = TestStore(initialState: InfoFeature.State(machine: "default", target: .group(project))) { InfoFeature() } withDependencies: {
                $0.hostClient = host.client
            }
            await store.send(.onAppear)
            await store.send(.showInFinder)
            await store.send(.memberTapped(members[1].id))
            await store.receive(\.delegate)
            #expect(host.revealed.value == ["~/code/shop"])

            // From the page: tapping a member selects it.
            let page = makeListStore()
            await load(page)
            await page.send(.selected(.group("shop")))
            let api = id(page, "shop-api-1")
            await page.send(.detail(.info(.memberTapped(api))))
            await page.receive(\.detail.info.delegate)
            #expect(page.state.selection == .container(api))
            await page.skipReceivedActions(strict: false)
        }
    }
}
