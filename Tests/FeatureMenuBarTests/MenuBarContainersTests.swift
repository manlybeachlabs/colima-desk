import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMenuBar

// T9: the running containers in the status menu (docs/spec-menubar.md, S30 to S41).

private func machine(_ name: String, _ status: MachineStatus, kubernetes: Bool = false) -> Machine {
    Machine(name: name, status: status, kubernetes: kubernetes)
}

private func box(_ name: String, project: String? = nil, ports: [PortBinding] = [], state: ContainerState = .running) -> Container {
    Container(id: "id-\(name)", name: name, image: "nginx", state: state, status: "Up", created: Date(timeIntervalSince1970: 0), ports: ports, composeProject: project)
}

private func names(_ entry: MenuEntry) -> [String] {
    switch entry {
    case let .project(name, _, containers): ["\(name):"] + containers.map(\.name)
    case let .container(container): [container.name]
    }
}

private func makeStore(_ state: MenuBarFeature.State, _ setup: @Sendable (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MenuBarFeature> {
    TestStore(initialState: state) { MenuBarFeature() } withDependencies: {
        $0.navigator = NavigatorClient(open: { _ in }, requests: { .finished })
        $0.activationPolicy = ActivationPolicyClient(apply: { _ in })
        $0.continuousClock = TestClock()
        $0.operationsClient.updates = { .finished }
        $0.contextClient.dockerContexts = { [] }
        $0.containersClient.list = { _ in [] }
        $0.kubeClient.pods = { _, _ in [] }
        $0.updatesClient.checkForUpdates = {}
        setup(&$0)
    }
}

private func loaded(_ machines: [Machine], _ containers: [String: [Container]]) -> MenuBarFeature.State {
    var state = MenuBarFeature.State(phase: .loaded, machines: machines)
    state.containers = containers
    return state
}

@MainActor
@Suite struct MenuBarContainersTests {
    // MARK: the model

    /// One submenu per Compose project (its running containers inside, by name), then one per lone container; stopped ones and
    /// Kubernetes' own k8s_* containers are not listed; one machine shows no machine header.
    @Test func CASE_MBR_30_groupsByProject() {
        let list = [box("shop-web-1", project: "shop"), box("shop-db-1", project: "shop"), box("shop-migrate-1", project: "shop", state: .exited),
                    box("blog-wp-1", project: "blog"), box("dev-ubuntu"), box("cache"), box("old", state: .exited), box("k8s_POD_x")]
        let section = MenuContainersSection.build(machines: [machine("default", .running), machine("work", .stopped)], containers: ["default": list])
        #expect(section.groups.map(\.machine) == ["default"])
        #expect(!section.showsMachineHeaders)
        #expect(section.groups[0].entries.map(names) == [["blog:", "blog-wp-1"], ["shop:", "shop-db-1", "shop-web-1"], ["cache"], ["dev-ubuntu"]])
        #expect(section.hiddenCount == 0 && !section.isEmpty)
    }

    /// Two running machines: a group (and a header) per machine in the machines' order; a stopped machine's containers are not listed.
    @Test func CASE_MBR_31_twoMachinesGrouped() {
        let machines = [machine("default", .running), machine("work", .running), machine("old", .stopped)]
        let section = MenuContainersSection.build(machines: machines, containers: ["default": [box("a")], "work": [], "old": [box("ghost")]])
        #expect(section.showsMachineHeaders)
        #expect(section.groups.map(\.machine) == ["default", "work"])
        #expect(section.groups[1].entries.isEmpty && !section.groups[1].unknown)
        #expect(!section.groups.flatMap(\.entries).flatMap(names).contains("ghost"))
    }

    /// At most 10 entries over all machines, then "N more in Colima Desk…" counting the containers not listed.
    @Test func CASE_MBR_32_limitThenMore() async {
        let lone = (1...12).map { box(String(format: "c%02d", $0)) }
        let project = [box("p-a", project: "zz"), box("p-b", project: "zz")]
        let section = MenuContainersSection.build(machines: [machine("default", .running)], containers: ["default": lone + project])
        #expect(section.groups[0].entries.count == MenuContainersSection.limit)
        #expect(names(section.groups[0].entries[0]) == ["zz:", "p-a", "p-b"])        // projects first
        #expect(section.hiddenCount == 3)                                                 // c10, c11, c12
        let two = MenuContainersSection.build(machines: [machine("a", .running), machine("b", .running)],
                                              containers: ["a": Array(lone.prefix(8)), "b": Array(lone.suffix(4))])
        #expect(two.groups.map(\.entries.count) == [8, 2] && two.hiddenCount == 2)
        // The more item opens the Containers page.
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = makeStore(loaded([machine("default", .running)], ["default": lone])) {
            $0.navigator = NavigatorClient(open: { r in opened.withValue { $0.append(r) } }, requests: { .finished })
        }
        await store.send(.containersMoreTapped)
        await store.receive(.delegate(.openWindow))
        #expect(opened.value == [NavigationRequest(page: .containers)])
    }

    /// Open in Browser: one item per published TCP port on this Mac ("localhost:8080"), each once; none for UDP or unpublished ports;
    /// a published 443 opens with https.
    @Test func CASE_MBR_33_portsOfAContainer() async {
        let web = box("web", ports: [PortBinding(hostPort: 8080, containerPort: 80), PortBinding(hostIP: "::", hostPort: 8080, containerPort: 80),
                                     PortBinding(hostPort: 8443, containerPort: 443), PortBinding(hostPort: 5353, containerPort: 53, proto: "udp"),
                                     PortBinding(hostPort: nil, containerPort: 9000)])
        let item = MenuContainer(web, machine: "default")
        #expect(item.ports == [8080, 8443])
        #expect(item.ports.map(MenuContainer.portTitle) == ["localhost:8080", "localhost:8443"])
        #expect(item.url(8080).absoluteString == "http://localhost:8080" && item.url(8443).absoluteString == "https://localhost:8443")
        #expect(MenuContainer(box("plain"), machine: "default").ports.isEmpty)
        let urls = LockIsolated<[URL]>([])
        let store = makeStore(loaded([machine("default", .running)], ["default": [web]])) { $0.hostClient.openURL = { u in urls.withValue { $0.append(u) } } }
        await store.send(.openPortTapped(item.url(8080)))
        #expect(urls.value == [URL(string: "http://localhost:8080")!])
    }

    /// Nothing running reads "No containers running"; a machine whose containers were never read shows no such line yet.
    @Test func CASE_MBR_34_nothingRunning() {
        let none = MenuContainersSection.build(machines: [machine("default", .running)], containers: ["default": [box("x", state: .exited)]])
        #expect(none.isEmpty && none.groups[0].entries.isEmpty && !none.groups[0].unknown)
        let stopped = MenuContainersSection.build(machines: [machine("default", .stopped)], containers: [:])
        #expect(stopped.groups.isEmpty && stopped.isEmpty)
        let unread = MenuContainersSection.build(machines: [machine("default", .running)], containers: [:])
        #expect(unread.groups[0].unknown)
    }

    /// The machine's submenu items by state, the docker mark in its title, and the Kubernetes line.
    @Test func CASE_MBR_35_machineItemsAndKubernetes() {
        #expect(MachineItem.items(for: .running, busy: false) == [.stop, .restart, .useForDocker, .open])
        #expect(MachineItem.items(for: .stopped, busy: false) == [.start, .open])
        #expect(MachineItem.items(for: .error, busy: false) == [.start, .open])
        #expect(MachineItem.items(for: .starting, busy: false) == [.open])
        #expect(MachineItem.items(for: .running, busy: true) == [.useForDocker, .open])
        #expect(MachineItem.allTitles == ["Start", "Stop", "Restart", "Use for docker commands", "Open in Colima Desk"])
        var state = loaded([machine("default", .running, kubernetes: true), machine("work", .running)], [:])
        #expect(state.kubernetesLines.isEmpty)                     // pods not read yet
        state.pods = ["default": 6]
        #expect(state.kubernetesLines.map(\.title) == ["Kubernetes: 6 pods running"])
        state.machines[1].kubernetes = true
        state.pods["work"] = 1
        #expect(state.kubernetesLines.map(\.title) == ["Kubernetes on default: 6 pods running", "Kubernetes on work: 1 pod running"])
    }

    // MARK: reading

    /// Opening the menu reads the containers of each running machine (and the running pods where Kubernetes is on); the stopped one
    /// is not read.
    @Test func CASE_MBR_36_readsOnOpen() async {
        let machines = [machine("default", .running, kubernetes: true), machine("work", .stopped)]
        let read = LockIsolated<[String]>([])
        let store = makeStore(MenuBarFeature.State(phase: .loaded, machines: machines)) {
            var client = MachinesClient()
            client.list = { machines }
            $0.machinesClient = client
            $0.containersClient.list = { name in read.withValue { $0.append(name) }; return [box("web"), box("old", state: .exited)] }
            $0.kubeClient.pods = { _, _ in
                [Pod(namespace: "a", name: "p1", phase: "Running", ready: 1, total: 1, created: .distantPast),
                 Pod(namespace: "a", name: "p2", phase: "Succeeded", ready: 0, total: 1, created: .distantPast)]
            }
        }
        await store.send(.onAppear) { $0.containersWanted = true }
        await store.receive(\.loaded) { $0.containersWanted = false; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) {
            $0.reading = []
            $0.containers = ["default": [box("web")]]
            $0.pods = ["default": 1]
        }
        #expect(read.value == ["default"])
        #expect(store.state.header == "default running · 1 container")
        #expect(store.state.kubernetesLines.map(\.title) == ["Kubernetes: 1 pod running"])
    }

    /// A slow engine never blocks the menu: while the read runs the last known list stays with "Updating…"; a failed read keeps it too
    /// and says why; a machine that stopped meanwhile drops its list.
    @Test func CASE_MBR_37_slowEngineKeepsTheLastList() async {
        let gate = AsyncStream<Void>.makeStream()
        let machines = [machine("default", .running)]
        let fail = LockIsolated(false)
        let store = makeStore(loaded(machines, ["default": [box("web")]])) {
            var client = MachinesClient()
            client.list = { machines }
            $0.machinesClient = client
            $0.containersClient.list = { _ in
                for await _ in gate.stream { break }
                if fail.value { throw DeskError(.commandFailed, "Docker did not answer") }
                return [box("web"), box("api")]
            }
        }
        await store.send(.onAppear) { $0.containersWanted = true }
        await store.receive(\.loaded) { $0.containersWanted = false; $0.reading = ["default"] }
        #expect(store.state.updating)
        #expect(store.state.containersSection.groups[0].entries.map(names) == [["web"]])     // the last known list
        gate.continuation.yield()
        await store.receive(\.containersLoaded) { $0.reading = []; $0.containers = ["default": [box("web"), box("api")]] }
        fail.setValue(true)
        await store.send(.onAppear) { $0.containersWanted = true }
        await store.receive(\.loaded) { $0.containersWanted = false; $0.reading = ["default"] }
        gate.continuation.yield()
        await store.receive(\.containersLoaded) {
            $0.reading = []
            $0.readProblems = ["default": "Couldn't read the containers of default. Docker did not answer"]
        }
        #expect(store.state.containersSection.groups[0].entries.count == 2)
        // A late answer for a machine that stopped meanwhile is dropped.
        await store.send(.loaded(.success([machine("default", .stopped)]))) {
            $0.machines = [machine("default", .stopped)]
            $0.containers = [:]
            $0.readProblems = [:]
        }
        await store.send(.containersLoaded(machine: "default", .success([box("web")]), pods: nil))
        #expect(store.state.containersSection.groups.isEmpty)
    }

    // MARK: actions

    /// A container's Restart and Stop run at once (no question, like OrbStack), then the containers are read again.
    @Test func CASE_MBR_38_containerRestartAndStop() async {
        let calls = LockIsolated<[String]>([])
        let store = makeStore(loaded([machine("default", .running)], ["default": [box("web")]])) {
            $0.containersClient.restart = { m, id in calls.withValue { $0.append("restart \(m) \(id)") } }
            $0.containersClient.stop = { m, id in calls.withValue { $0.append("stop \(m) \(id)") } }
            $0.containersClient.list = { _ in [] }
        }
        await store.send(.containerActionTapped(machine: "default", id: "id-web", .restart)) { $0.containerBusy = ["id-web"] }
        await store.receive(\.containerActionFinished) { $0.containerBusy = []; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) { $0.reading = []; $0.containers = ["default": []] }
        await store.send(.containerActionTapped(machine: "default", id: "id-web", .stop)) { $0.containerBusy = ["id-web"] }
        await store.receive(\.containerActionFinished) { $0.containerBusy = []; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) { $0.reading = [] }
        #expect(calls.value == ["restart default id-web", "stop default id-web"])
        // One in flight: a second press does nothing.
        var busy = loaded([machine("default", .running)], ["default": [box("web")]])
        busy.containerBusy = ["id-web"]
        let again = makeStore(busy)
        await again.send(.containerActionTapped(machine: "default", id: "id-web", .restart))
    }

    /// A project's Restart All and Stop All act on every member; a member's failure is said.
    @Test func CASE_MBR_39_projectActions() async {
        let calls = LockIsolated<[String]>([])
        let store = makeStore(loaded([machine("default", .running)], ["default": [box("shop-web-1", project: "shop")]])) {
            $0.containersClient.projectAction = { m, p, a in
                calls.withValue { $0.append("\(a.rawValue) \(m) \(p)") }
                return a == .stop ? [ProjectMemberResult(id: "x", name: "shop-db-1", action: "stop", outcome: .failed, error: DeskError(.commandFailed, "it hung"))] : []
            }
        }
        await store.send(.projectActionTapped(machine: "default", project: "shop", .restart)) { $0.containerBusy = ["default/shop"] }
        await store.receive(\.containerActionFinished) { $0.containerBusy = []; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) { $0.reading = []; $0.containers = ["default": []] }
        await store.send(.projectActionTapped(machine: "default", project: "shop", .stop)) { $0.containerBusy = ["default/shop"] }
        await store.receive(\.containerActionFinished) { $0.containerBusy = []; $0.containerProblem = "shop: it hung"; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) { $0.reading = [] }
        #expect(calls.value == ["restart default shop", "stop default shop"])
    }

    /// Logs and Terminal open the window on that container's tab of that machine; the Kubernetes line opens Pods; a machine's Open in
    /// Colima Desk selects it on Machines.
    @Test func CASE_MBR_40_opensTheWindowThere() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = makeStore(loaded([machine("work", .running)], [:])) {
            $0.navigator = NavigatorClient(open: { r in opened.withValue { $0.append(r) } }, requests: { .finished })
        }
        await store.send(.containerTabTapped(machine: "work", id: "id-web", .logs))
        await store.receive(.delegate(.openWindow))
        await store.send(.containerTabTapped(machine: "work", id: "id-web", .terminal))
        await store.receive(.delegate(.openWindow))
        await store.send(.kubernetesTapped("work"))
        await store.receive(.delegate(.openWindow))
        await store.send(.machineOpenTapped("work"))
        await store.receive(.delegate(.openWindow))
        #expect(opened.value == [
            NavigationRequest(page: .containers, selection: "id-web?tab=logs", machine: "work"),
            NavigationRequest(page: .containers, selection: "id-web?tab=terminal", machine: "work"),
            NavigationRequest(page: .kubernetes, machine: "work"),
            NavigationRequest(page: .machines, selection: "work"),
        ])
        #expect(MenuContainerTab.parse("id-web?tab=logs")! == ("id-web", "logs"))
        #expect(MenuContainerTab.parse("id-web") == nil && MenuContainerTab.parse(nil) == nil && MenuContainerTab.parse("?tab=logs") == nil)
    }

    /// Stop on a machine with running containers asks first ("Stop default?", the window comes forward); Cancel keeps it running,
    /// Stop stops it. With none running it stops at once; Restart restarts.
    @Test func CASE_MBR_41_machineStopAsks() async {
        let calls = LockIsolated<[String]>([])
        let list = LockIsolated([machine("default", .running)])
        let store = makeStore(loaded([machine("default", .running)], ["default": [box("web"), box("db")]])) {
            var client = MachinesClient()
            client.list = { list.value }
            client.stop = { n in calls.withValue { $0.append("stop \(n)") }; list.setValue([machine(n, .stopped)]) }
            client.restart = { n in calls.withValue { $0.append("restart \(n)") } }
            $0.machinesClient = client
        }
        #expect(store.state.runningContainers(of: "default") == 2)
        #expect(MenuBarWords.stopMessage(running: 2) == "Its 2 running containers stop too, and docker commands that use it stop working until you start it again.")
        await store.send(.itemTapped("default")) { $0.stopQuestion = "default" }
        await store.send(.stopCancelled) { $0.stopQuestion = nil }
        #expect(calls.value.isEmpty)
        await store.send(.restartTapped("default")) {
            $0.busy = ["default"]
            $0.machines[0].status = .stopping
            $0.containers = [:]
        }
        await store.receive(\.itemFinished) { $0.busy = []; $0.machines[0].status = .running; $0.reading = ["default"] }
        await store.receive(\.containersLoaded) { $0.reading = []; $0.containers = ["default": []] }
        // Now nothing runs on it: Stop goes at once.
        store.dependencies.containersClient.list = { _ in [box("web")] }
        await store.send(.itemTapped("default")) {
            $0.busy = ["default"]
            $0.machines[0].status = .stopping
            $0.containers = [:]
        }
        await store.receive(\.itemFinished) { $0.busy = []; $0.machines[0].status = .stopped }
        #expect(calls.value == ["restart default", "stop default"])
        // And the question path to the end.
        list.setValue([machine("default", .running)])
        let asked = makeStore(loaded([machine("default", .running)], ["default": [box("web")]])) {
            var client = MachinesClient()
            client.list = { list.value }
            client.stop = { n in calls.withValue { $0.append("stop \(n)") }; list.setValue([machine(n, .stopped)]) }
            $0.machinesClient = client
        }
        await asked.send(.itemTapped("default")) { $0.stopQuestion = "default" }
        await asked.send(.stopConfirmed) {
            $0.stopQuestion = nil
            $0.busy = ["default"]
            $0.machines[0].status = .stopping
            $0.containers = [:]
        }
        await asked.receive(\.itemFinished) { $0.busy = []; $0.machines[0].status = .stopped }
        #expect(calls.value.last == "stop default")
    }

    /// Check for Updates… near Settings… asks the updater (its own window answers).
    @Test func CASE_MBR_43_checkForUpdates() async {
        let asked = LockIsolated(0)
        let store = makeStore(MenuBarFeature.State()) { $0.updatesClient.checkForUpdates = { asked.withValue { $0 += 1 } } }
        await store.send(.checkForUpdatesTapped)
        #expect(asked.value == 1)
        #expect(UpdatesWords.checkForUpdates == "Check for Updates…")
    }

    /// The fake world (busy-20): the menu lists shop, blog and metrics and three lone containers; T8: no other app's name anywhere.
    @Test func CASE_MBR_42_busy20FromTheFakeWorld() async {
        let world = World(scenario: .busy20, delay: .zero)
        let store = makeStore(MenuBarFeature.State()) { world.clients.install(into: &$0) }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        await store.receive(\.containersLoaded)
        let entries = store.state.containersSection.groups.flatMap(\.entries)
        #expect(entries.map(names).map { $0[0] } == ["blog:", "metrics:", "shop:", "cache", "dev-ubuntu", "docs"])
        #expect(store.state.header == "default running · 14 containers")
        let words = [store.state.header] + entries.flatMap(names) + store.state.machines.map { store.state.machineTitle($0) } + MachineItem.allTitles
        for other in ["OrbStack", "Docker Desktop", "Rancher", "Podman", "Another Docker app"] { #expect(!words.contains { $0.contains(other) }) }
    }
}
