import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the Kubernetes page (rendered by CastleUIRender), one per state.
/// Each surface starts from a loaded state, so nothing is fetched while it is drawn.
public enum KubernetesSurfaces {
    static let now = Date(timeIntervalSince1970: 1_780_000_000)

    static func pod(_ ns: String, _ name: String, phase: String = "Running", ready: Int = 1, total: Int = 1, restarts: Int = 0, age: TimeInterval = 7_200, node: String? = "colima") -> Pod {
        Pod(namespace: ns, name: name, phase: phase, ready: ready, total: total, restarts: restarts, created: now.addingTimeInterval(-age), node: node, ip: "10.42.0.\(abs(name.hashValue) % 200 + 5)",
            containers: ["app"], labels: ["app": name])
    }

    static func service(_ ns: String, _ name: String, type: String = "ClusterIP", ip: String? = "10.43.12.7", ports: [KubeServicePort] = [KubeServicePort(port: 80, targetPort: "8080")]) -> KubeService {
        // `kubernetes` has no selector, as in a real cluster (its Open is dimmed, T5).
        KubeService(namespace: ns, name: name, type: type, clusterIP: ip, ports: ports, created: now.addingTimeInterval(-86_400), selector: name == "kubernetes" ? [:] : ["app": name])
    }

    static let pods: [Pod] = [
        pod("default", "web-6d8f7c9b4-x2k9p", restarts: 0, age: 3_600),
        pod("default", "api-5c7b8d6f9-m4t2q", restarts: 2, age: 86_400),
        pod("default", "worker-7f9c4b5d8-p8r3z", phase: "CrashLoopBackOff", ready: 0, restarts: 14, age: 172_800),
        pod("default", "migrate-job-lk2xp", phase: "Succeeded", ready: 0, age: 400_000),
        pod("kube-system", "coredns-6799fbcd5-9xz4v", age: 604_800),
        pod("kube-system", "traefik-54b7d6f6c-jq7wn", age: 604_800),
        pod("kube-system", "local-path-provisioner-6c86858495-5tkvd", age: 604_800),
        pod("kube-system", "metrics-server-54fd9b65b-b2h5l", restarts: 1, age: 604_800),
        pod("shop", "db-0", age: 259_200),
        pod("shop", "cache-8b9d5f4c7-n6v8s", phase: "Pending", ready: 0, age: 90, node: nil),
    ]

    static let services: [KubeService] = [
        service("default", "kubernetes", ip: "10.43.0.1", ports: [KubeServicePort(name: "https", port: 443, targetPort: "6443")]),
        service("default", "web", type: "LoadBalancer", ports: [KubeServicePort(port: 80, targetPort: "8080", nodePort: 31080), KubeServicePort(name: "tls", port: 443, targetPort: "8443", nodePort: 31443)]),
        service("default", "api", type: "NodePort", ports: [KubeServicePort(port: 8080, targetPort: "8080", nodePort: 30808)]),
        service("kube-system", "kube-dns", ip: "10.43.0.10", ports: [KubeServicePort(name: "dns", port: 53, targetPort: "53", proto: "UDP"), KubeServicePort(name: "dns-tcp", port: 53, targetPort: "53")]),
        service("shop", "db", ip: nil, ports: [KubeServicePort(port: 5432, targetPort: "5432")]),
    ]

    static let namespaces = ["default", "kube-system", "shop"]

    static let longPods: [Pod] = pods + [
        pod("integration-suite-namespace-with-a-long-name", "a-remarkably-long-pod-name-created-by-a-generator-for-the-integration-suite-6d8f7c9b4-x2k9p", restarts: 128, age: 31_536_000, node: "worker-node-with-a-long-hostname-01"),
    ]
    static let manyPods: [Pod] = pods + (1...60).map { pod("default", "batch-\($0)-5c7b8d6f9-\(String(format: "%05d", $0))", restarts: $0 % 4, age: Double($0) * 5_000) }

    @MainActor
    static func page(_ section: KubernetesFeature.Section = .pods, pods: [Pod] = KubernetesSurfaces.pods, services: [KubeService] = KubernetesSurfaces.services, load: KubernetesFeature.Load = .loaded,
                     machine: String? = "default", engine: EngineState? = nil, edit: (inout KubernetesFeature.State) -> Void = { _ in }) -> AnyView {
        var state = KubernetesFeature.State(section: section)
        state.$machine.withLock { $0 = machine }
        state.$engine.withLock { $0 = engine ?? .running(machine: machine ?? "default") }
        state.loadedMachine = machine
        state.load = load
        state.namespaces = namespaces
        state.pods = pods
        state.services = services
        edit(&state)
        let store = Store(initialState: state) { KubernetesFeature() } withDependencies: {
            $0.kubeClient.namespaces = { _ in try await Task.sleep(for: .seconds(3600)); return [] }
            $0.kubeClient.pods = { _, _ in try await Task.sleep(for: .seconds(3600)); return [] }
            $0.kubeClient.services = { _, _ in try await Task.sleep(for: .seconds(3600)); return [] }
            $0.kubeClient.portForwards = { try await Task.sleep(for: .seconds(3600)); return [] }
        }
        return AnyView(PaletteRoot { KubernetesView(store: store) }.environment(\.isStaticRender, true))
    }

    static let logLines: [LogLine] = (0..<12).map { i in
        LogLine(stream: i == 7 ? .stderr : .stdout, time: now.addingTimeInterval(Double(i)), text: i == 7 ? "WARN slow upstream response (812ms)" : "GET /healthz 200 \(i + 1)ms")
    }

    /// Turn On running: the edit restarts the machine; Docker is up, Kubernetes starts.
    static let turnOnProgress: OperationProgress = {
        var op = DeskOperation(kind: .edit, machine: "default", state: .running, started: now)
        op.steps = [OperationStep(step: .vm, status: .done, started: now, finished: now + 9), OperationStep(step: .docker, status: .done, started: now + 9, finished: now + 14),
                    OperationStep(step: .kubernetes, status: .running, started: now + 14)]
        op.progress = ["provisioning ...", "starting ..."]
        return OperationProgress(op, now: now + 41)
    }()

    /// Turning Kubernetes on, the first time: Docker up, Colima downloading k3s (42 of about 240 MB) (T3).
    static let turnOnDownloading: OperationProgress = {
        var op = DeskOperation(kind: .edit, machine: "default", state: .running, started: now)
        op.steps = .plan(.edit, kubernetes: true, turningKubernetesOn: true)
        op.steps.begin(.docker, at: now + 9)
        op.steps.begin(.kubernetesDownload, at: now + 14)
        op.steps[0].started = now
        op.progress = ["Provisioning Kubernetes…", "Downloading and installing Kubernetes…"]
        op.purpose = .kubernetesOn
        op.downloadedBytes = 42_000_000
        op.fraction = KubernetesDownload.fraction(42_000_000)
        return OperationProgress(op, now: now + 35)
    }()

    public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "kubernetes.pods", scenario: .k8sOn) { page() },
        // Owner's last notes (T2): the Finished fold open.
        SnapshotSurface(id: "kubernetes.pods-finished-open", scenario: .k8sOn) { page { $0.inactiveOpen = true } },
        SnapshotSurface(id: "kubernetes.pod-selected", scenario: .k8sOn) { page { $0.selectedPod = "default/api-5c7b8d6f9-m4t2q" } },
        SnapshotSurface(id: "kubernetes.pod-crashing", scenario: .k8sOn) { page { $0.selectedPod = "default/worker-7f9c4b5d8-p8r3z" } },
        SnapshotSurface(id: "kubernetes.pod-logs", scenario: .k8sOn) {
            page { $0.selectedPod = "default/web-6d8f7c9b4-x2k9p"; $0.podTab = .logs; $0.logs = .init(podID: "default/web-6d8f7c9b4-x2k9p", lines: logLines) }
        },
        SnapshotSurface(id: "kubernetes.delete-confirm", scenario: .k8sOn) { page { $0.selectedPod = "default/api-5c7b8d6f9-m4t2q"; $0.pendingDelete = "default/api-5c7b8d6f9-m4t2q" } },
        SnapshotSurface(id: "kubernetes.toast", scenario: .k8sOn) { page { $0.toast = "Deleted pod api-5c7b8d6f9-m4t2q" } },
        SnapshotSurface(id: "kubernetes.namespace-filtered", scenario: .k8sOn) { page { $0.namespace = "kube-system" } },
        SnapshotSurface(id: "kubernetes.services", scenario: .k8sOn) { page(.services) },
        SnapshotSurface(id: "kubernetes.service-selected", scenario: .k8sOn) { page(.services) { $0.selectedService = "default/web" } },
        SnapshotSurface(id: "kubernetes.services-filtered", scenario: .k8sOn) { page(.services) { $0.namespace = "shop" } },
        SnapshotSurface(id: "kubernetes.loading", scenario: .k8sOn) { page(pods: [], services: [], load: .loading) { $0.namespaces = [] } },
        SnapshotSurface(id: "kubernetes.empty-pods", scenario: .k8sOn) { page(pods: [], services: []) },
        SnapshotSurface(id: "kubernetes.empty-services", scenario: .k8sOn) { page(.services, pods: [], services: []) },
        SnapshotSurface(id: "kubernetes.off", scenario: .busy20) { page(pods: [], services: [], load: .off) { $0.namespaces = [] } },
        SnapshotSurface(id: "kubernetes.error", scenario: .error) {
            page(pods: [], services: [], load: .failed(DeskError(.dockerUnreachable, "The cluster is not answering", recovery: "Check that the machine is running"))) { $0.namespaces = [] }
        },
        // K1 parity: Sort & Filter, the Terminal and Stats tabs, Turn On Kubernetes in place.
        SnapshotSurface(id: "kubernetes.sort-status-running", scenario: .k8sOn) { page { $0.podSort = .status; $0.podFilter = .running } },
        SnapshotSurface(id: "kubernetes.sort-age", scenario: .k8sOn) { page { $0.podSort = .age } },
        SnapshotSurface(id: "kubernetes.filter-running-empty", scenario: .k8sOn) {
            page(pods: pods.filter { $0.phase != "Running" }) { $0.podFilter = .running }
        },
        SnapshotSurface(id: "kubernetes.pod-terminal", scenario: .k8sOn) { page { $0.selectedPod = "default/web-6d8f7c9b4-x2k9p"; $0.podTab = .terminal } },
        SnapshotSurface(id: "kubernetes.pod-terminal-not-running", scenario: .k8sOn) { page { $0.selectedPod = "shop/cache-8b9d5f4c7-n6v8s"; $0.podTab = .terminal } },
        SnapshotSurface(id: "kubernetes.pod-stats", scenario: .k8sOn) {
            page { $0.selectedPod = "default/web-6d8f7c9b4-x2k9p"; $0.podTab = .stats; $0.podStats = .usage(cpuMillicores: 3, memoryBytes: 12 << 20) }
        },
        SnapshotSurface(id: "kubernetes.pod-stats-no-metrics", scenario: .k8sOn) {
            page { $0.selectedPod = "default/web-6d8f7c9b4-x2k9p"; $0.podTab = .stats; $0.podStats = .noMetricsServer }
        },
        SnapshotSurface(id: "kubernetes.pod-stats-not-yet", scenario: .k8sOn) {
            page { $0.selectedPod = "shop/cache-8b9d5f4c7-n6v8s"; $0.podTab = .stats; $0.podStats = .notYet }
        },
        SnapshotSurface(id: "kubernetes.turn-on-confirm", scenario: .busy20) {
            page(pods: [], services: [], load: .off) { $0.namespaces = []; $0.turnOn = .asking(machine: "default") }
        },
        SnapshotSurface(id: "kubernetes.turn-on-progress", scenario: .busy20) {
            page(pods: [], services: [], load: .off, engine: .starting(machine: "default", progress: turnOnProgress)) { $0.namespaces = []; $0.turnOn = .running(machine: "default") }
        },
        SnapshotSurface(id: "kubernetes.turn-on-failed", scenario: .busy20) {
            page(pods: [], services: [], load: .off) { $0.namespaces = []; $0.turnOn = .failed(machine: "default", message: "error starting vm: exit status 1") }
        },
        // Owner review: the first Turn On downloads k3s (T3), Turn Off asks the same notice (T4), Services that cannot be opened (T5).
        SnapshotSurface(id: "kubernetes.turn-on-downloading", scenario: .busy20) {
            page(pods: [], services: [], load: .off, engine: .starting(machine: "default", progress: turnOnDownloading)) { $0.namespaces = []; $0.turnOn = .running(machine: "default") }
        },
        SnapshotSurface(id: "kubernetes.turn-off-confirm", scenario: .k8sOn) { page { $0.turningOff = true; $0.turnOn = .asking(machine: "default") } },
        SnapshotSurface(id: "kubernetes.service-no-selector", scenario: .k8sOn) { page(.services) { $0.selectedService = "default/kubernetes" } },
        SnapshotSurface(id: "kubernetes.service-open-failed", scenario: .k8sOn) {
            page(.services) {
                $0.selectedService = "default/web"
                $0.openFailure = .init(serviceID: "default/web", words: "Couldn't open web: none of its pods is running yet. Try again when one is.",
                                       details: "error: unable to forward port because pod is not running. Current status=Pending")
            }
        },
        SnapshotSurface(id: "pods.engine-off.restarting-kubernetes", scenario: .busy20) { page(engine: .starting(machine: "default", progress: turnOnDownloading)) },
        SnapshotSurface(id: "kubernetes.long-names", scenario: .k8sOn) { page(pods: longPods) { $0.selectedPod = longPods.last?.id } },
        SnapshotSurface(id: "kubernetes.many-rows", scenario: .k8sOn) { page(pods: manyPods) },
    ] + EngineOffSamples.states.flatMap { item in
        [SnapshotSurface(id: "pods.engine-off.\(item.name)", scenario: item.scenario) { page(engine: item.state) },
         SnapshotSurface(id: "services.engine-off.\(item.name)", scenario: item.scenario) { page(.services, engine: item.state) }]
    }
}
