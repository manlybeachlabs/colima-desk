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
                       kube: ((inout KubeClient) -> Void)? = nil, containers: ((inout ContainersClient) -> Void)? = nil) -> TestStoreOf<KubernetesFeature> {
    let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(1))
    @Shared(.selectedMachine) var selected: String?
    $selected.withLock { $0 = machine }
    let store = TestStore(initialState: KubernetesFeature.State()) { KubernetesFeature() } withDependencies: {
        var client = world.clients.kube
        kube?(&client)
        $0.kubeClient = client
        var containersClient = world.clients.containers
        containers?(&containersClient)
        $0.containersClient = containersClient
        $0.machinesClient = world.clients.machines
        $0.hostClient = HostClient(openURL: { url in openedURLs.append(url) }, revealInFinder: { _ in }, copy: { _ in })
        $0.navigator = NavigatorClient(open: { opened.append($0) }, requests: { .finished })
        $0.continuousClock = TestClock()
        $0.date = .constant(Date(timeIntervalSince1970: 1_800_000_000))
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
        #expect(store.state.pods.count == 10)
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
        #expect(store.state.subtitle == "Pods · 10 in all namespaces")
        await store.send(.setNamespace("kube-system"))
        #expect(store.state.subtitle == "Pods · 6 in kube-system")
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
        #expect(store.state.namespace == nil && store.state.visiblePods.count == 10)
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

    @Test func CASE_K8S_06_logsStreamAsksTheTail() async {
        // The pod log goes through KubeClient.logsTail: the last lines of the current container, then it follows.
        let asked = Box<[String]>([])
        let store = makeStore(kube: { client in
            let world = client.logsTail
            client.logsTail = { machine, namespace, pod, container, tail, previous in
                asked.append("\(pod) tail=\(tail.map(String.init) ?? "all") previous=\(previous)")
                return world(machine, namespace, pod, container, tail, previous)
            }
        })
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.logs))
        await store.receive(\.logsEnded)
        #expect(asked.value == ["redis-0 tail=\(KubernetesFeature.logsTail) previous=false"])
        #expect(store.state.logs?.lines.count == 50)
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
        await store.send(.selectPod("default/web-7d4b9c8f6d-2xkqj"))
        await store.send(.deleteTapped)
        await store.send(.deleteConfirmed)
        await store.receive(\.deleted)
        #expect(store.state.toast == "Deleted pod web-7d4b9c8f6d-2xkqj")
        await store.receive(\.reloadQuietly)
        await store.receive(\.loaded)
        // The ReplicaSet's replacement has a new name; the list is read again after a delete, as on a real cluster.
        #expect(!store.state.pods.contains { $0.name == "web-7d4b9c8f6d-2xkqj" })
        #expect(store.state.selectedPod == nil && store.state.pendingDelete == nil)
        #expect(store.state.pods.count == 10)
        // A StatefulSet's pod comes back under the same name (seen on the real tools, M4r): the read shows it again.
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteConfirmed)
        await store.receive(\.deleted)
        await store.receive(\.reloadQuietly)
        await store.receive(\.loaded)
        #expect(store.state.pods.contains { $0.name == "redis-0" })
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_10_deleteCancelled() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteCancelled)
        #expect(store.state.pendingDelete == nil && store.state.pods.count == 10)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_11_deleteFails() async {
        let store = makeStore { $0.delete = { _, _, _, _ in throw DeskError(.permissionDenied, "The cluster refused") } }
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.deleteTapped)
        await store.send(.deleteConfirmed)
        await store.receive(\.deleted)
        #expect(store.state.pods.count == 10)
        #expect(store.state.toast == "Couldn't delete the pod: Kubernetes refused it.")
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
        #expect(store.state.toast == "Couldn't open web: kubectl could not forward its port.")
        #expect(store.state.openFailure?.details == "port 80 is in use")
        let udpOnly = KubeService(namespace: "x", name: "dns", ports: [KubeServicePort(port: 53, targetPort: "53", proto: "UDP")], created: Date(), selector: ["k8s-app": "dns"])
        #expect(KubernetesPresentation.openPort(of: udpOnly) == nil)
        await store.send(.onDisappear)

        // A service with only UDP ports: Open says so and starts no forward.
        let udpStore = makeStore { $0.services = { _, _ in [udpOnly] } }
        await loaded(udpStore)
        await udpStore.send(.openService("x/dns", port: nil))
        #expect(udpStore.state.toast == "dns has only UDP ports, which a browser can't open.")
        #expect(udpStore.state.forwards.isEmpty)
        await udpStore.send(.onDisappear)
    }

    /// A press of Open that cannot start a forward is never silent: a service that left the list, or no machine, says why and what to do (phase M5).
    @Test func CASE_K8S_36_openThatCannotStartIsNeverSilent() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.openService("default/gone", port: 80))
        #expect(store.state.toast == "Could not open the service: default/gone is no longer listed. Press Refresh and try again")
        #expect(store.state.forwards.isEmpty)
        await store.send(.onDisappear)

        let noMachine = makeStore(machine: nil)
        await noMachine.send(.openService("default/web", port: 80))
        #expect(noMachine.state.toast == "Could not open the service: no machine is selected. Choose a running machine on the Machines page")
        await noMachine.send(.onDisappear)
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
        #expect(store.state.load == .loaded && store.state.pods.count == 10)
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
        // A stopped machine is not an error (T12): the page stays quiet and the engine-off state speaks once the shell sees the stop.
        #expect(store.state.load == .idle)
        await store.send(.setNamespace("none"))
        #expect(store.state.visiblePods.isEmpty && store.state.visibleServices.isEmpty)
        await store.send(.onDisappear)
    }

    // MARK: Review round a-fix-5

    @Test func CASE_K8S_20_menuCommandsAct() async {
        let store = makeStore()
        await loaded(store)
        // Every id the page declares does something (the root forwards the id; the smoke flow `kubernetes` drives the real menu).
        await store.send(.menuCommand("kubernetes-services"))
        await store.receive(\.selectSection)
        #expect(store.state.section == .services)
        await store.send(.menuCommand("kubernetes-pods"))
        await store.receive(\.selectSection)
        #expect(store.state.section == .pods)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.menuCommand("kubernetes-logs"))
        await store.receive(\.setPodTab)
        #expect(store.state.podTab == .logs)
        await store.send(.menuCommand("kubernetes-delete"))
        await store.receive(\.deleteTapped)
        #expect(store.state.pendingDelete == "default/redis-0")
        await store.send(.menuCommand("kubernetes-refresh"))
        #expect(store.state.load == .loading)
        await store.skipReceivedActions()
        await store.send(.onDisappear)
        for command in KubernetesCommands.commands { #expect(command.id.hasPrefix("kubernetes-")) }
    }

    @Test func CASE_K8S_21_staleLoadNeverFillsAnotherMachine() async {
        let store = makeStore { client in
            let ok = client.namespaces
            client.namespaces = { machine in
                if machine == "default" { try await Task.sleep(for: .milliseconds(150)) }
                return try await ok(machine)
            }
        }
        await store.send(.onAppear)
        await store.send(.machineChanged("work"))
        await store.receive(\.loaded)
        let after = store.state.load
        try? await Task.sleep(for: .milliseconds(400))
        await store.skipReceivedActions(strict: false)
        #expect(store.state.load == after, "the slow answer of the first machine must not arrive")
        #expect(store.state.pods.isEmpty)
        // An answer that names another machine is dropped even if it gets through.
        await store.send(.loaded(.success(.init(pods: [], machine: "default"))))
        #expect(store.state.load == after)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_22_logsFailureIsShown() async {
        let store = makeStore { $0.logsTail = { _, _, _, _, _, _ in AsyncThrowingStream { $0.finish(throwing: DeskError(.commandFailed, "the pod has no logs yet")) } } }
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.logs))
        await store.receive(\.logsFailed)
        #expect(store.state.logs?.error == "the pod has no logs yet")
        await store.send(.retryLogs)
        #expect(store.state.logs?.error == nil)
        await store.receive(\.logsFailed)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_23_logsEndedEmptySaysSo() async {
        let store = makeStore { $0.logsTail = { _, _, _, _, _, _ in AsyncThrowingStream { $0.finish() } } }
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.logs))
        await store.receive(\.logsEnded)
        #expect(store.state.logs?.ended == true && store.state.logs?.lines.isEmpty == true && store.state.logs?.error == nil)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_24_forwardCanBeStopped() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        let id = store.state.forwards[0].id
        await store.send(.stopForward(id))
        await store.receive(\.forwardStopped)
        #expect(store.state.forwards.isEmpty)
        #expect(store.state.toast == "Stopped forwarding")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_24_forwardThatEndsSaysWhy() async {
        // A forward that kubectl ended (gone from portForwards without Stop): the toast gives portForwardFailure's words.
        let gone = Box<[Bool]>([])
        let store = makeStore(kube: { client in
            let forwards = client.portForwards
            client.portForwards = { !gone.value.isEmpty ? [] : try await forwards() }
            client.portForwardFailure = { _ in !gone.value.isEmpty ? "lost connection to pod" : nil }
        })
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        let forward = store.state.forwards[0]
        gone.append(true)
        await store.send(.reload)
        await store.receive(\.loaded)
        #expect(store.state.forwards.isEmpty)
        await store.receive(\.forwardEnded)
        #expect(store.state.toast == "Forwarding localhost:\(forward.localPort) to \(forward.service):\(forward.remotePort) ended: lost connection to pod")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_25_toastClearsWhenLeaving() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        #expect(store.state.toast != nil)
        await store.send(.onDisappear)
        #expect(store.state.toast == nil)
    }

    @Test func CASE_K8S_26_namespaceChangeHidesBothSelections() async {
        let store = makeStore()
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.selectService("default/web"))
        await store.send(.setNamespace("kube-system"))
        #expect(store.state.selectedPod == nil && store.state.selectedService == nil)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_27_leavingDuringLoadLoadsAgain() async {
        let store = makeStore { client in
            let ok = client.namespaces
            client.namespaces = { machine in try await Task.sleep(for: .milliseconds(100)); return try await ok(machine) }
        }
        await store.send(.onAppear)
        await store.send(.onDisappear)
        #expect(store.state.load == .idle)
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.load == .loaded)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_28_backOnTheLoadedPageReadsAgainAndShowsAStoppedMachine() async {
        let calls = LockIsolated(0)
        let store = makeStore { client in
            let ok = client.pods
            client.pods = { machine, namespace in
                let n = calls.withValue { $0 += 1; return $0 }
                if n == 2 { throw DeskError.machineNotRunning(machine) }
                return try await ok(machine, namespace)
            }
        }
        await loaded(store)
        await store.send(.onDisappear)
        await store.send(.onAppear)
        #expect(store.state.load == .loaded)   // the old list stays up while it is read again
        await store.receive(\.loaded)
        // A machine stopped meanwhile is not an error screen (T12, r4-01): what is shown stays until the shell's engine state says stopped,
        // then the engine-off state speaks.
        #expect(store.state.load == .loaded && store.state.pods.count == 10)
        // The machine is back: the page reads again on return, without a press on Try Again.
        await store.send(.onDisappear)
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.load == .loaded && store.state.pods.count == 10)
        await store.send(.onDisappear)
    }

    // m3-rev-5-01: a forward whose kubectl died is dropped at the next tick, and Open starts a new one instead of reusing the dead port.
    @Test func CASE_K8S_29_deadForwardIsNotReused() async {
        let urls = Box<[URL]>([])
        let dead = Box<[Bool]>([])
        let store = makeStore(openedURLs: urls, kube: { client in
            let forwards = client.portForwards
            client.portForwards = { !dead.value.isEmpty ? [] : try await forwards() }
            client.portForwardFailure = { _ in !dead.value.isEmpty ? "kubectl port-forward ended (status 9)" : nil }
        })
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        let first = store.state.forwards[0]
        dead.append(true)
        // The tick finds it gone and says why, without a Refresh.
        await store.send(.tick)
        await store.receive(\.forwardsChecked)
        #expect(store.state.forwards.isEmpty)
        await store.receive(\.forwardEnded)
        #expect(store.state.toast?.hasSuffix("ended: kubectl port-forward ended (status 9)") == true)
        await store.send(.onDisappear)
        _ = first
    }

    @Test func CASE_K8S_29_openChecksTheForwardIsAlive() async {
        let urls = Box<[URL]>([])
        let dead = Box<[Bool]>([])
        let store = makeStore(openedURLs: urls, kube: { client in
            let forwards = client.portForwards
            client.portForwards = { !dead.value.isEmpty ? [] : try await forwards() }
        })
        await loaded(store)
        await store.send(.openService("default/web", port: nil))
        await store.skipReceivedActions()
        dead.append(true)
        await store.send(.openService("default/web", port: 80))
        await store.skipReceivedActions()
        // A new forward was started (the old one is not reused) and opened.
        #expect(store.state.forwards.count == 1)
        #expect(urls.value.count == 2)
        await store.send(.onDisappear)
    }

    // m3-rev-5-02: the page notices the machine stopping while it is on screen (its event stream ends, as on the Containers page).
    @Test func CASE_K8S_30_machineStoppingOnScreenShowsStopped() async {
        let stopped = Box<[Bool]>([])
        let store = makeStore(kube: { client in
            let ok = client.pods
            client.pods = { machine, namespace in
                if !stopped.value.isEmpty { throw DeskError.machineNotRunning(machine) }
                return try await ok(machine, namespace)
            }
        }, containers: { client in
            // The machine's Docker event stream ends when it stops (as on the Containers page).
            client.events = { _ in AsyncThrowingStream { c in Task { try? await Task.sleep(for: .milliseconds(150)); c.finish() } } }
        })
        await loaded(store)
        await store.send(.selectPod(store.state.pods[0].id))
        await store.send(.setPodTab(.logs))
        stopped.append(true)
        // No onAppear, no Refresh: the end of the event stream alone makes the page read again.
        await store.receive(\.eventsReloadDue, timeout: .seconds(2))
        await store.receive(\.reloadQuietly, timeout: .seconds(2))
        await store.receive(\.loaded, timeout: .seconds(2))
        // Docker's refusal is quiet (T12): the pods stay until the shell's engine state says stopped, then the engine-off state shows; nothing
        // is read while the engine is known to be off.
        #expect(store.state.load == .loaded && !store.state.pods.isEmpty)
        store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await store.send(.engineChanged)
        await store.send(.reloadQuietly)
        #expect(store.state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
        await store.send(.onDisappear)
    }

    // m3-rev-2-08: a machine on its way down says "Stopping…", not "stopped".
    @Test func CASE_K8S_35_stoppingMachineSaysStopping() async {
        for (status, stopping) in [(MachineStatus.stopping, true), (.stopped, false)] {
            let store = makeStore(kube: { $0.pods = { machine, _ in throw DeskError.machineNotRunning(machine) } })
            store.dependencies.machinesClient.list = { [Machine(name: "default", status: status, cpus: 2, memoryBytes: 4 << 30, diskBytes: 60 << 30)] }
            // Only a refusal that lasts 10 s while the engine still reads as running is shown (before that the page stays quiet).
            let now = LockIsolated(Date(timeIntervalSince1970: 1_800_000_000))
            store.dependencies.date = .init { now.value }
            await store.send(.onAppear)
            await store.receive(\.loaded, timeout: .seconds(2))
            #expect(store.state.load == .idle)
            now.withValue { $0 += 11 }
            await store.send(.reload)
            await store.receive(\.loaded, timeout: .seconds(2))
            await store.receive(\.machineStatusChecked, timeout: .seconds(2))
            #expect(store.state.machineStopping == stopping)
            await store.send(.onDisappear)
        }
    }

    // m3-rev-5-03: the age clock moves with the date dependency, not a static.
    @Test func CASE_K8S_31_ageClockFollowsTheDate() async {
        let now = LockIsolated(Date(timeIntervalSince1970: 1_800_000_000))
        let store = makeStore()
        store.dependencies.date = .init { now.value }
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.now == Date(timeIntervalSince1970: 1_800_000_000))
        now.setValue(Date(timeIntervalSince1970: 1_800_086_400))
        await store.send(.tick)
        #expect(store.state.now == Date(timeIntervalSince1970: 1_800_086_400))
        await store.send(.onDisappear)
    }

    // m3-rev-5-10: previous logs of a restarted pod.
    @Test func CASE_K8S_32_previousLogsAreAsked() async {
        let asked = Box<[Bool]>([])
        let store = makeStore { client in
            let tail = client.logsTail
            client.logsTail = { m, ns, pod, c, n, previous in asked.append(previous); return tail(m, ns, pod, c, n, previous) }
        }
        await loaded(store)
        let api = store.state.pods.first { $0.restarts > 0 }!
        await store.send(.selectPod(api.id))
        await store.send(.setPodTab(.logs))
        await store.send(.setPreviousLogs(true))
        #expect(asked.value == [false, true] && store.state.previousLogs)
        await store.send(.onDisappear)
    }

    // m3-rev-5-08: Open on a TLS port uses https.
    @Test func CASE_K8S_33_openOnTlsPortUsesHttps() {
        #expect(KubernetesFeature.url(5000, remotePort: 443).scheme == "https")
        #expect(KubernetesFeature.url(5000, remotePort: 80).scheme == "http")
    }

    // T12: the one engine-off state on Pods and Services: a machine known to be off is not asked; Start starts it in place; the cluster is read
    // when the engine turns running.
    @Test func CASE_K8S_37_engineOffStartInPlace() async {
        let started = LockIsolated<[String]>([])
        let reads = LockIsolated(0)
        let store = makeStore(kube: { client in
            let ok = client.pods
            client.pods = { machine, namespace in reads.withValue { $0 += 1 }; return try await ok(machine, namespace) }
        })
        store.dependencies.machinesClient.start = { name in started.withValue { $0.append(name) } }
        store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await store.send(.onAppear)
        await store.send(.reloadQuietly)
        #expect(reads.value == 0 && store.state.load == .idle)
        #expect(store.state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
        await store.send(.engineOff(.start))
        await store.skipInFlightEffects()
        #expect(started.value == ["default"])
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        await store.send(.engineChanged)
        await store.receive(\.loaded, timeout: .seconds(2))
        #expect(store.state.load == .loaded && reads.value == 1)
        await store.send(.onDisappear)
    }
}

// MARK: K1 parity: Sort & Filter, Terminal and Stats tabs, Turn On Kubernetes in place

@MainActor @Suite(.serialized) struct KubernetesParityTests {
    @Test func CASE_K8S_40_sortAndFilterPods() async {
        let store = makeStore()
        await loaded(store)
        // Name is the default order (then namespace); every pod shows (All Pods).
        #expect(store.state.podSort == .name && store.state.podFilter == .all)
        #expect(store.state.visiblePods.map(\.name) == store.state.pods.map(\.name).sorted { $0.localizedStandardCompare($1) == .orderedAscending })
        // Status: problems first (the crash-looping api).
        await store.send(.setPodSort(.status))
        #expect(store.state.visiblePods.first?.name.hasPrefix("api-") == true)
        // Running only hides the crash-looping pod, and its selection.
        await store.send(.selectPod("default/api-5f6c7b8d9-lm3np"))
        await store.send(.setPodFilter(.running))
        #expect(store.state.visiblePods.count == 7 && store.state.visiblePods.allSatisfy { $0.phase == "Running" })
        #expect(store.state.selectedPod == nil)
        // Age: newest first.
        await store.send(.setPodSort(.age))
        let ages = store.state.visiblePods.map(\.created)
        #expect(ages == ages.sorted(by: >))
        await store.send(.setPodFilter(.all))
        #expect(store.state.visiblePods.count == 10)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_41_terminalTabOpensAShellInThePod() async throws {
        let asked = LockIsolated<[String]>([])
        let store = makeStore(kube: { client in
            let ok = client.exec
            client.exec = { machine, namespace, pod, container, size in asked.withValue { $0.append("\(machine) \(namespace)/\(pod)") }; return try await ok(machine, namespace, pod, container, size) }
        })
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.terminal))
        #expect(store.state.podTab == .terminal)
        let opener = try #require(store.state.terminalOpener)
        let session = try await opener.open(TerminalSize(columns: 80, rows: 24))
        #expect(asked.value == ["default default/redis-0"])
        await session.close()
        // Another pod closes the tab (Info), and the menu command opens it again.
        await store.send(.selectPod("default/web-7d4b9c8f6d-2xkqj"))
        #expect(store.state.podTab == .info && store.state.terminalOpener == nil)
        await store.send(.menuCommand("kubernetes-terminal"))
        await store.receive(\.setPodTab)
        #expect(store.state.podTab == .terminal && store.state.terminalOpener != nil)
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_42_statsTabShowsFiguresOrSaysWhyNot() async {
        let answer = LockIsolated<PodMetrics>(.usage(cpuMillicores: 3, memoryBytes: 12 << 20))
        let reads = LockIsolated(0)
        let store = makeStore(kube: { client in
            client.top = { _, _, _ in reads.withValue { $0 += 1 }; return answer.value }
        })
        await loaded(store)
        await store.send(.selectPod("default/redis-0"))
        await store.send(.setPodTab(.stats))
        #expect(store.state.podStats == .loading)
        await store.receive(\.statsLoaded)
        #expect(store.state.podStats == .usage(cpuMillicores: 3, memoryBytes: 12 << 20))
        #expect(KubernetesPresentation.cpu(millicores: 3) == "0.3%")
        // No metrics-server: the calm line, read again every few ticks.
        answer.setValue(.noMetricsServer)
        for _ in 0..<KubernetesFeature.statsEveryTicks { await store.send(.tick) }
        await store.receive(\.statsLoaded, timeout: .seconds(2))
        #expect(store.state.podStats == .noMetricsServer && reads.value == 2)
        // A failed read says so; leaving the tab forgets the figures.
        store.dependencies.kubeClient.top = { _, _, _ in throw DeskError(.commandFailed, "kubectl failed") }
        await store.send(.setPodTab(.info))
        #expect(store.state.podStats == nil)
        await store.send(.setPodTab(.stats))
        await store.receive(\.statsLoaded)
        #expect(store.state.podStats == .failed("kubectl failed"))
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_43_turnOnAsksThenEditsTheMachineInPlace() async {
        let edits = LockIsolated<[MachineConfig]>([])
        let store = makeStore(.busy20)
        let edit = store.dependencies.machinesClient.edit
        store.dependencies.machinesClient.edit = { config in edits.withValue { $0.append(config) }; try await edit(config) }
        await loaded(store)
        #expect(store.state.load == .off)
        #expect(KubernetesWords.offTitle("default") == "Kubernetes is off for default")
        #expect(KubernetesWords.offLine("default").contains("Kubernetes runs inside a Colima machine and is turned on for each machine"))
        // Asks first; Cancel changes nothing.
        await store.send(.turnOnTapped)
        #expect(store.state.turnOn == .asking(machine: "default"))
        await store.send(.turnOnCancelled)
        #expect(store.state.turnOn == nil && edits.value.isEmpty)
        // Turn On: the machine is edited with Kubernetes on (its other settings kept), progress shows in place, then the cluster is read.
        await store.send(.turnOnTapped)
        await store.send(.turnOnConfirmed)
        #expect(store.state.turnOn == .running(machine: "default"))
        await store.receive(\.turnOnFinished, timeout: .seconds(5))
        #expect(edits.value.count == 1 && edits.value.first?.kubernetes == true && edits.value.first?.name == "default")
        // The progress stays until the cluster answers (no flash of the off state), then a toast.
        #expect(store.state.turnOn == .reading(machine: "default"))
        await store.receive(\.loaded, timeout: .seconds(5))
        #expect(store.state.load == .loaded)
        #expect(store.state.turnOn == nil && store.state.toast == "Kubernetes is on for default")
        await store.send(.onDisappear)
    }

    @Test func CASE_K8S_44_turnOnFailureSaysWhyWithTryAgain() async {
        let store = makeStore(.busy20)
        store.dependencies.machinesClient.edit = { _ in throw DeskError(.commandFailed, "error starting vm: exit status 1") }
        await loaded(store)
        await store.send(.turnOnTapped)
        await store.send(.turnOnConfirmed)
        await store.receive(\.turnOnFinished)
        #expect(store.state.turnOn == .failed(machine: "default", message: "error starting vm: exit status 1"))
        // Try Again asks again.
        await store.send(.turnOnTapped)
        #expect(store.state.turnOn == .asking(machine: "default"))
        await store.send(.onDisappear)
    }

    /// T5 (owner 4): `kubernetes` has no selector: no active Open (dimmed, help and detail say why in one line), and a press never shows
    /// kubectl's message; a forward that fails anyway reads plain words with kubectl's text under Details.
    @Test func CASE_K8S_45_serviceWithoutSelectorHasNoOpen() async {
        let store = makeStore()
        await loaded(store)
        let kubernetes = store.state.services.first { $0.name == "kubernetes" }!
        #expect(KubernetesPresentation.openPort(of: kubernetes) == nil)
        #expect(KubernetesPresentation.cannotOpen(kubernetes) == "kubernetes has no selector, so no pod answers for it and it can't be opened from here.")
        #expect(KubernetesPresentation.cannotOpen(kubernetes, port: kubernetes.ports[0]) != nil)
        let web = store.state.services.first { $0.name == "web" }!
        #expect(KubernetesPresentation.cannotOpen(web) == nil && KubernetesPresentation.openPort(of: web) == 80)
        let dns = store.state.services.first { $0.name == "kube-dns" }!
        #expect(KubernetesPresentation.cannotOpen(dns, port: dns.ports[0]) == "UDP ports can't be opened in a browser.")
        #expect(KubernetesPresentation.cannotOpen(dns, port: dns.ports[1]) == nil)
        await store.send(.openService(kubernetes.id, port: 443))
        #expect(store.state.toast == "kubernetes has no selector, so no pod answers for it and it can't be opened from here.")
        #expect(store.state.forwards.isEmpty)
        await store.send(.onDisappear)
    }

    /// Stop forwarding, delete a pod and turn Kubernetes off fail in plain words, never kubectl's or Colima's message alone (ev-or1).
    @Test func CASE_K8S_50_otherFailuresInPlainWords() {
        let raw = DeskError(.commandFailed, "Error from server (NotFound): pods \"web-1\" not found")
        #expect(KubernetesPresentation.plainFailure("Couldn't delete the pod", raw) == "Couldn't delete the pod: it is already gone. Press Refresh.")
        let refused = DeskError(.commandFailed, "The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port? connection refused")
        #expect(KubernetesPresentation.plainFailure("Couldn't stop forwarding", refused).hasPrefix("Couldn't stop forwarding: Kubernetes did not answer"))
        let other = DeskError(.commandFailed, "exit status 1: something odd")
        #expect(!KubernetesPresentation.plainFailure("Couldn't turn off Kubernetes for default", other).contains("exit status"))
    }

    @Test func CASE_K8S_46_forwardFailureInPlainWordsWithDetails() async {
        let raw = "cannot attach to *v1.Service: invalid service 'kubernetes': Service is defined without a selector"
        let store = makeStore { $0.portForward = { _, _, _, _, _ in throw DeskError(.commandFailed, raw) } }
        await loaded(store)
        await store.send(.openService("default/web", port: 80))
        await store.receive(\.forwarded)
        #expect(store.state.toast == "Couldn't open web: it has no pods behind it.")
        #expect(store.state.toast?.contains("v1.Service") == false)
        #expect(store.state.openFailure == .init(serviceID: "default/web", words: "Couldn't open web: it has no pods behind it.", details: raw))
        #expect(KubernetesPresentation.forwardFailure(service: "api", DeskError(.commandFailed, "unable to listen on any of the requested ports"))
                == "Couldn't open api: no free port on this Mac to forward it to. Try again.")
        // A new Open clears the old failure.
        store.dependencies.kubeClient.portForward = { machine, ns, svc, remote, _ in PortForward(id: "pf-1", machine: machine, namespace: ns, service: svc, localPort: 50_000, remotePort: remote) }
        await store.send(.openService("default/web", port: 80))
        #expect(store.state.openFailure == nil)
        await store.send(.onDisappear)
    }

    /// T4 (owner 8): Turn Off asks with the same notice, edits the machine with Kubernetes off, then the page says it is off with Turn On.
    @Test func CASE_K8S_47_turnOffAsksThenShowsOffWithTurnOn() async {
        let edits = LockIsolated<[MachineConfig]>([])
        let store = makeStore()
        let edit = store.dependencies.machinesClient.edit
        store.dependencies.machinesClient.edit = { config in edits.withValue { $0.append(config) }; try await edit(config) }
        await loaded(store)
        #expect(store.state.load == .loaded)
        await store.send(.turnOffTapped)
        #expect(store.state.turnOn == .asking(machine: "default") && store.state.turningOff)
        // Cancel changes nothing.
        await store.send(.turnOnCancelled)
        #expect(store.state.turnOn == nil && !store.state.turningOff && edits.value.isEmpty && store.state.load == .loaded)
        await store.send(.turnOffTapped)
        await store.send(.turnOnConfirmed)
        #expect(store.state.turnOn == .running(machine: "default"))
        await store.receive(\.turnOnFinished, timeout: .seconds(5))
        #expect(edits.value.count == 1 && edits.value.first?.kubernetes == false && edits.value.first?.kubernetesVersion == nil)
        #expect(store.state.load == .off && store.state.turnOn == nil && store.state.pods.isEmpty)
        #expect(store.state.toast == "Kubernetes is off for default")
        // The off state offers Turn On, which asks the on notice.
        await store.send(.turnOnTapped)
        #expect(store.state.turnOn == .asking(machine: "default") && !store.state.turningOff)
        await store.send(.onDisappear)
    }

    /// T2: one notice, the same words wherever Kubernetes is switched (this page, the Machines Edit sheet and Info row build them from it).
    @Test func CASE_K8S_48_oneNoticeBeforeKubernetesTurnsOnOrOff() {
        let on = KubernetesNotice(machine: "default", turningOn: true)
        #expect(on.title == "Turn on Kubernetes for default?")
        #expect(on.message == "default restarts: its containers stop for about a minute and come back. The first time, Colima downloads Kubernetes (k3s, about 240 MB) and starts it inside default.")
        #expect(on.confirmTitle == "Turn On")
        let off = KubernetesNotice(machine: "default", turningOn: false)
        #expect(off.title == "Turn off Kubernetes for default?")
        #expect(off.message.hasPrefix("default restarts: its containers stop for about a minute and come back."))
        #expect(off.confirmTitle == "Turn Off")
        #expect(KubernetesNotice.whoDownloads == "Colima downloads and starts Kubernetes; Colima Desk shows its progress.")
    }

    /// Owner's last notes (T2): the pods that finished (k3s's helm installs, Succeeded) fold under "Finished" at the end; the choice is
    /// kept in the app's settings; folding hides a selected finished pod.
    @Test func CASE_K8S_51_finishedPodsFolded() async throws {
        let store = makeStore()
        await loaded(store)
        #expect(store.state.finishedPods.map(\.name).sorted() == ["helm-install-traefik-9xw2d", "helm-install-traefik-crd-6kq7v"])
        #expect(store.state.activePods.count == 8 && !store.state.inactiveShown)
        #expect(KubernetesPresentation.isFinished(Pod(namespace: "x", name: "job", phase: "Failed", ready: 0, total: 1, created: .now)))
        await store.send(.inactiveFoldToggled)
        #expect(store.state.inactiveOpen && store.state.inactiveShown)
        let finished = try #require(store.state.finishedPods.first)
        await store.send(.selectPod(finished.id))
        await store.send(.inactiveFoldToggled)
        await store.receive(\.selectPod)
        #expect(!store.state.inactiveOpen && store.state.selectedPod == nil)
        await store.send(.onDisappear)
    }
}

