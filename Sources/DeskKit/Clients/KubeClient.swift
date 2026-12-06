import Dependencies
import DependenciesMacros
import Foundation

/// Kubernetes of a machine with Kubernetes on (kubectl on the machine's context).
/// `liveValue` is set by the app root from DeskBackend (`KubeClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct KubeClient: Sendable {
    public var namespaces: @Sendable (_ machine: String) async throws -> [String]
    /// Pods of a namespace; nil for all namespaces.
    public var pods: @Sendable (_ machine: String, _ namespace: String?) async throws -> [Pod]
    public var services: @Sendable (_ machine: String, _ namespace: String?) async throws -> [KubeService]
    /// Log lines of a pod (first container unless named); follows until cancelled.
    public var logs: @Sendable (_ machine: String, _ namespace: String, _ pod: String, _ container: String?) -> AsyncThrowingStream<LogLine, any Error> = { _, _, _, _ in .finished() }
    /// Like `logs` with the last `tail` lines only (nil: the whole log) and, when `previous`, the log of the container that ran before the last restart.
    public var logsTail: @Sendable (_ machine: String, _ namespace: String, _ pod: String, _ container: String?, _ tail: Int?, _ previous: Bool) -> AsyncThrowingStream<LogLine, any Error> = { _, _, _, _, _, _ in .finished() }
    public var delete: @Sendable (_ machine: String, _ kind: KubeObjectKind, _ namespace: String, _ name: String) async throws -> Void
    /// Forwards a local port to a service port; `localPort` nil picks a free one.
    public var portForward: @Sendable (_ machine: String, _ namespace: String, _ service: String, _ remotePort: Int, _ localPort: Int?) async throws -> PortForward
    public var stopPortForward: @Sendable (_ id: String) async throws -> Void
    /// The running port forwards.
    public var portForwards: @Sendable () async throws -> [PortForward]
    /// Why a forward ended by itself (the last words of kubectl); nil while it runs or when it was stopped.
    public var portForwardFailure: @Sendable (_ id: String) async -> String? = { _ in nil }
    /// Stops every forward (the app quitting).
    public var stopAllPortForwards: @Sendable () async -> Void = {}
    /// A shell in a pod's container with a TTY (`kubectl exec -it <pod> -- sh`), for the pod's Terminal tab.
    public var exec: @Sendable (_ machine: String, _ namespace: String, _ pod: String, _ container: String?, _ size: TerminalSize) async throws -> any TerminalSession = { _, _, _, _, _ in
        throw DeskError.notBuiltYet
    }
    /// The pod's CPU and memory now (`kubectl top pod`), or why there are none (no metrics-server, or no sample yet).
    public var top: @Sendable (_ machine: String, _ namespace: String, _ pod: String) async throws -> PodMetrics = { _, _, _ in .noMetricsServer }
}

/// The answer of `kubectl top pod`: the figures, or why there are none.
public enum PodMetrics: Equatable, Sendable {
    /// CPU in millicores (1000 is one CPU) and memory in bytes.
    case usage(cpuMillicores: Int, memoryBytes: Int64)
    /// The cluster has no metrics API (metrics-server is not installed or not answering).
    case noMetricsServer
    /// metrics-server runs but has no sample of this pod yet (it reads every 15 s or so).
    case notYet
}

extension KubeClient: TestDependencyKey {
    public static let testValue = KubeClient()
    public static var previewValue: KubeClient { PreviewWorld.value(KubeClient.self) ?? KubeClient() }
}

extension DependencyValues {
    public var kubeClient: KubeClient {
        get { self[KubeClient.self] }
        set { self[KubeClient.self] = newValue }
    }
}
