import DeskKit
import Foundation
import Testing

@Suite struct DeskKitTests {
    @Test func composeGroupingKeepsLooseContainers() {
        let a = Container(id: "a", name: "p-web-1", image: "nginx", state: .running, status: "Up", created: Date(), composeProject: "p", composeService: "web")
        let b = Container(id: "b", name: "solo", image: "alpine", state: .exited, status: "Exited", created: Date())
        let grouped = ComposeProject.group([b, a])
        #expect(grouped.projects.map(\.name) == ["p"])
        #expect(grouped.loose.map(\.id) == ["b"])
        #expect(grouped.projects.first?.runningCount == 1)
    }

    @Test func deskErrorWrapsOtherErrors() {
        #expect(DeskError.wrap(CancellationError()).code == .cancelled)
        #expect(DeskError.wrap(DeskError.notBuiltYet) == .notBuiltYet)
        struct Other: Error {}
        #expect(DeskError.wrap(Other()).code == .unknown)
    }

    @Test func modelsRoundTripThroughJSON() throws {
        let config = MachineConfig(name: "dev", cpus: 6, mounts: [MachineMount(location: "~/code", writable: true)], env: ["A": "1"], activate: true)
        let data = try JSONEncoder().encode(config)
        #expect(try JSONDecoder().decode(MachineConfig.self, from: data) == config)
    }

    @Test func navigatorFansOutRequests() async {
        let navigator = Navigator()
        let stream = navigator.requests()
        navigator.open(NavigationRequest(page: .volumes, selection: "shop_db-data"))
        var iterator = stream.makeAsyncIterator()
        #expect(await iterator.next() == NavigationRequest(page: .volumes, selection: "shop_db-data"))
    }

    @Test func pageSlugsAreTheAgreedOnes() {
        #expect(Page.allCases.map(\.rawValue) == ["containers", "machines", "images", "volumes", "networks", "kubernetes", "monitor", "commands", "about", "settings"])
        #expect(Scenario.allCases.map(\.rawValue) == ["empty", "no-colima", "all-stopped", "busy-20", "compose-3", "k8s-on", "two-running", "busy-200", "error"])
    }
}
