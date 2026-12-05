import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureKubernetes

final class Box<Value: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Value
    init(_ value: Value) { stored = value }
    var value: Value { lock.withLock { stored } }
    func append<E>(_ element: E) where Value == [E] { lock.withLock { stored.append(element) } }
}

/// Opens a fake world, selects the machine and builds the store on the fake kube client.
@MainActor
private func makeStore(_ scenario: Scenario = .k8sOn, machine: String? = "default", openedURLs: Box<[URL]> = .init([]), opened: Box<[NavigationRequest]> = .init([]),
                       kube: ((inout KubeClient) -> Void)? = nil) -> TestStoreOf<KubernetesFeature> {
    let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(1))
    @Shared(.selectedMachine) var selected: String?
    $selected.withLock { $0 = machine }
    let store = TestStore(initialState: KubernetesFeature.State()) { KubernetesFeature() } withDependencies: {
        var client = world.clients.kube
        kube?(&client)
        $0.kubeClient = client
        $0.hostClient = HostClient(openURL: { url in openedURLs.append(url) }, revealInFinder: { _ in }, copy: { _ in })
        $0.navigator = NavigatorClient(open: { opened.append($0) }, requests: { .finished })
        $0.continuousClock = TestClock()
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    return store
}

@MainActor
private func loaded(_ store: TestStoreOf<KubernetesFeature>) async {
    await store.send(.onAppear)
    await store.receive(\.loaded)
}

@MainActor @Suite(.serialized) struct KubernetesTests {
    @Test func CASE_K8S_01_podsListShowsColumns() async {
        let store = makeStore()
        await loaded(store)
        #expect(store.state.load == .loaded)
        #expect(store.state.pods.count == 8)
        let api = store.state.pods.first { $0.name.hasPrefix("api-") }!
        #expect(KubernetesPresentation.status(of: api) == .init(shape: .triangle, word: "CrashLoopBackOff"))
        let web = store.state.pods.first { $0.name.hasPrefix("web-") }!
        #expect(KubernetesPresentation.status(of: web) == .init(shape: .dot, word: "Running"))
        #expect(web.node == "colima")
        #expect(KubernetesPresentation.age(of: web.created, now: web.created.addingTimeInterval(7_300)) == "2h")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_02_titleCounts() async {
        let store = makeStore()
        await loaded(store)
        #expect(store.state.subtitle == "Pods · 8 in all namespaces")
        await store.send(.setNamespace("kube-system"))
        #expect(store.state.subtitle == "Pods · 4 in kube-system")
        await store.send(.selectSection(.services))
        #expect(store.state.subtitle == "Services · 2 in kube-system")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_03_namespaceFilterNarrows() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.setNamespace("default"))
        #expect(store.state.visiblePods.allSatisfy { $0.namespace == "default" } && store.state.visiblePods.count == 4)
        #expect(store.state.visibleServices.allSatisfy { $0.namespace == "default" } && store.state.visibleServices.count == 4)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_04_allNamespacesResets() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.setNamespace("default"))
        await store.send(.setNamespace(nil))
        #expect(store.state.namespace == nil && store.state.visiblePods.count == 8)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_05_selectShowsDetails() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        #expect(store.state.podDetail?.name == "redis-0")
        await store.send(.selectPod("default/redis-0"))
        #expect(store.state.selectedPod == nil && store.state.podDetail == nil)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_06_logsStream() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.logs))
        #expect(store.state.logs?.podID == "default/redis-0")
        await store.receive(\.logsEnded)
        #expect(store.state.logs?.lines.count == 50)
        #expect(store.state.logs?.lines.first?.text.hasPrefix("redis-0") == true)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_07_leavingLogsCancels() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.logs))
        await store.send(.setPodTab(.info))
        #expect(store.state.logs == nil && store.state.podTab == .info)
        await store.send(.setPodTab(.logs))
        await store.send(.selectPod("default/web-7d4b9c8f6d-2xkqj"))
        #expect(store.state.logs == nil && store.state.podTab == .info)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_08_deleteAsks() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        #expect(store.state.pendingDelete == "default/redis-0")
        #expect(store.state.pods.contains { $0.name == "redis-0" })
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_09_deleteConfirmed() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteConfirmed)
        await store.skipReceivedActions()
        #expect(!store.state.pods.contains { $0.name == "redis-0" })
        #expect(store.state.selectedPod == nil && store.state.pendingDelete == nil)
        #expect(store.state.pods.count == 7)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_10_deleteCancelled() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteCancelled)
        #expect(store.state.pendingDelete == nil && store.state.pods.count == 8)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_11_deleteFails() async {
        let store = makeStore { $0.delete = { _, _, _, _ in throw DeskError(.permissionDenied, "The cluster refused") } }
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteConfirmed)
        await store.skipReceivedActions()
        #expect(store.state.pods.count == 8)
        await store.send(.deleted("x", .failure(DeskError(.permissionDenied, "The cluster refused"))))
        #expect(store.state.toast == "Could not delete the pod: The cluster refused")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_12_servicesListColumns() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectSection(.services))
        let web = store.state.visibleServices.first { $0.name == "web" }!
        #expect(web.type == "NodePort")
        #expect(KubernetesPresentation.ports(of: web) == "80:30080/TCP")
        #expect(KubernetesPresentation.clusterIP(of: web) == "10.43.12.7")
        let dns = store.state.visibleServices.first { $0.name == "kube-dns" }!
        #expect(KubernetesPresentation.ports(of: dns) == "53/UDP, 53/TCP")
        #expect(store.state.visibleServices.count == 6)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_13_openForwardsAndOpens() async {
        let urls = Box<[URL]>([])
        let store = makeStore(openedURLs: urls)
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        #expect(store.state.forwards.count == 1)
        let forward = store.state.forwards[0]
        #expect(forward.service == "web" && forward.remotePort == 80)
        #expect(urls.value == [URL(string: "http://localhost:\(forward.localPort)")!])
        #expect(store.state.toast == "Forwarding localhost:\(forward.localPort) to web:80")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_14_openReusesForward() async {
        let urls = Box<[URL]>([])
        let store = makeStore(openedURLs: urls)
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        await store.send(.openService("default/web", port: 80))
        try? await Task.sleep(for: .milliseconds(100))
        #expect(store.state.forwards.count == 1)
        #expect(urls.value.count == 2 && urls.value[0] == urls.value[1])
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_15_openFailsOrNoPort() async {
        let store = makeStore { $0.portForward = { _, _, _, _, _ in throw DeskError(.commandFailed, "port 80 is in use") } }
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        #expect(store.state.forwards.isEmpty)
        #expect(store.state.toast == "Could not open the service: port 80 is in use")
        let udpOnly = KubeService(namespace: "x", name: "dns", ports: [KubeServicePort(port: 53, targetPort: "53", proto: "UDP")], created: Date())
        #expect(KubernetesPresentation.openPort(of: udpOnly) == nil)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_16_kubernetesOffState() async {
        let store = makeStore(.busy20)
        await loaded(store)
        #expect(store.state.load == .off)
        #expect(store.state.pods.isEmpty)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_17_enableOpensEditSheet() async {
        let opened = Box<[NavigationRequest]>([])
        let store = makeStore(.busy20, opened: opened)
        await loaded(store)
        await store.send(.enableTapped)
        await store.skipInFlightEffects()
        #expect(opened.value == [NavigationRequest(page: .machines, selection: "edit/default?kubernetes=on", machine: "default")])
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_18_loadingErrorRetry() async {
        let calls = Box<[Int]>([])
        let store = makeStore { client in
            let ok = client.namespaces
            client.namespaces = { machine in
                calls.append(1)
                if calls.value.count == 1 { throw DeskError(.commandFailed, "kubectl could not reach the cluster") }
                return try await ok(machine)
            }
        }
        await store.send(.onAppear)
        #expect(store.state.load == .loading)
        await store.receive(\.loaded)
        #expect(store.state.load == .failed(DeskError(.commandFailed, "kubectl could not reach the cluster")))
        await store.send(.reload)
        await store.receive(\.loaded)
        #expect(store.state.load == .loaded && store.state.pods.count == 8)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_19_emptyAndMachineChange() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.setNamespace("default"))
        await store.send(.selectPod("default/redis-0"))
        await store.send(.machineChanged("work"))
        #expect(store.state.namespace == nil && store.state.selectedPod == nil && store.state.pods.isEmpty)
        await store.receive(\.loaded)
        if case .failed = store.state.load {} else { Issue.record("expected a failed load for a stopped machine, got \(store.state.load)") }
        await store.send(.setNamespace("none"))
        #expect(store.state.visiblePods.isEmpty && store.state.visibleServices.isEmpty)
        await store.send(.onDisappear)
    }
}
