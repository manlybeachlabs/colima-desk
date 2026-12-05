import ComposableArchitecture
import DeskKit
import Foundation

/// The Kubernetes page: Pods and Services of the selected machine (see docs/spec-kubernetes.md).
@Reducer
public struct KubernetesFeature: Sendable {
    public enum Section: String, CaseIterable, Equatable, Sendable { case pods, services }
    public enum PodTab: String, CaseIterable, Equatable, Sendable { case info, logs }

    public enum Load: Equatable, Sendable {
        case idle, loading, loaded, off
        case failed(DeskError)
    }

    /// What one load brings back.
    public struct Snapshot: Equatable, Sendable {
        public var namespaces: [String]
        public var pods: [Pod]
        public var services: [KubeService]
        public var forwards: [PortForward]
        public init(namespaces: [String] = [], pods: [Pod] = [], services: [KubeService] = [], forwards: [PortForward] = []) {
            self.namespaces = namespaces; self.pods = pods; self.services = services; self.forwards = forwards
        }
    }

    public struct Logs: Equatable, Sendable {
        public var podID: String
        public var lines: [LogLine] = []
        public var error: String?
        public init(podID: String, lines: [LogLine] = [], error: String? = nil) { self.podID = podID; self.lines = lines; self.error = error }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        @Shared(.selectedMachine) public var machine: String?
        public var loadedMachine: String?
        public var load: Load = .idle
        public var section: Section = .pods
        public var podTab: PodTab = .info
        public var namespaces: [String] = []
        /// nil is "All namespaces".
        public var namespace: String?
        public var pods: [Pod] = []
        public var services: [KubeService] = []
        public var forwards: [PortForward] = []
        public var selectedPod: String?
        public var selectedService: String?
        public var logs: Logs?
        public var pendingDelete: String?
        public var toast: String?

        /// `sidebar-pods` opens with `State(section: .pods)`, `sidebar-services` with `State(section: .services)`.
        public init(section: Section = .pods) { self.section = section }

        public var visiblePods: [Pod] { pods.filter { namespace == nil || $0.namespace == namespace } }
        public var visibleServices: [KubeService] { services.filter { namespace == nil || $0.namespace == namespace } }
        public var scopeWord: String { namespace.map { "in \($0)" } ?? "in all namespaces" }
        public var subtitle: String {
            switch section {
            case .pods: "Pods · \(visiblePods.count) \(scopeWord)"
            case .services: "Services · \(visibleServices.count) \(scopeWord)"
            }
        }
        public var podDetail: Pod? { selectedPod.flatMap { id in pods.first { $0.id == id } } }
        public var serviceDetail: KubeService? { selectedService.flatMap { id in services.first { $0.id == id } } }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case machineChanged(String?)
        case reload
        case loaded(Result<Snapshot, DeskError>)
        case selectSection(Section)
        case setNamespace(String?)
        case selectPod(String?)
        case selectService(String?)
        case setPodTab(PodTab)
        case logLine(LogLine)
        case logsEnded(String)
        case deleteTapped
        case deleteConfirmed
        case deleteCancelled
        case deleted(String, Result<String, DeskError>)
        case openService(String, port: Int?)
        case forwarded(Result<PortForward, DeskError>)
        case enableTapped
        case openSelection(String)
        case dismissToast
        /// A menu command of `KubernetesCommands` (the root forwards the id).
        case menuCommand(String)
    }

    enum CancelID { case watch, logs, toast }

    /// The selection string the Navigator sends to the Machines page: "edit/<machine>?kubernetes=on".
    /// CONTRACT-REQUEST: the Machines page and the shell must read this form (asked of the coordinator).
    public static func enableRequest(machine: String) -> NavigationRequest {
        NavigationRequest(page: .machines, selection: "edit/\(machine)?kubernetes=on", machine: machine)
    }

    @Dependency(\.kubeClient) var kube
    @Dependency(\.hostClient) var host
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                let watch = Effect<Action>.run { [machine = state.$machine] send in
                    for await value in machine.publisher.values { await send(.machineChanged(value)) }
                }.cancellable(id: CancelID.watch, cancelInFlight: true)
                if state.loadedMachine == state.machine, state.load != .idle { return watch }
                return .merge(watch, startLoad(&state, state.machine))

            case .onDisappear:
                state.logs = nil
                state.podTab = .info
                return .merge(.cancel(id: CancelID.watch), .cancel(id: CancelID.logs), .cancel(id: CancelID.toast))

            case let .machineChanged(machine):
                guard machine != state.loadedMachine else { return .none }
                state.namespace = nil
                state.selectedPod = nil
                state.selectedService = nil
                state.pendingDelete = nil
                state.podTab = .info
                state.logs = nil
                state.pods = []; state.services = []; state.namespaces = []
                return .merge(.cancel(id: CancelID.logs), startLoad(&state, machine))

            case .reload:
                return startLoad(&state, state.machine)

            case let .loaded(.success(snapshot)):
                state.load = .loaded
                state.namespaces = snapshot.namespaces
                state.pods = snapshot.pods
                state.services = snapshot.services
                state.forwards = snapshot.forwards
                if let ns = state.namespace, !snapshot.namespaces.contains(ns) { state.namespace = nil }
                if let id = state.selectedPod, !snapshot.pods.contains(where: { $0.id == id }) { state.selectedPod = nil; state.logs = nil; state.podTab = .info }
                if let id = state.selectedService, !snapshot.services.contains(where: { $0.id == id }) { state.selectedService = nil }
                return .none

            case let .loaded(.failure(error)):
                state.load = error.code == .kubernetesOff ? .off : .failed(error)
                state.pods = []; state.services = []
                return .none

            case let .selectSection(section):
                state.section = section
                return section == .pods ? .none : stopLogs(&state)

            case let .setNamespace(namespace):
                state.namespace = namespace
                if let id = state.selectedPod, state.visiblePods.contains(where: { $0.id == id }) == false { state.selectedPod = nil; return stopLogs(&state) }
                if let id = state.selectedService, state.visibleServices.contains(where: { $0.id == id }) == false { state.selectedService = nil }
                return .none

            case let .selectPod(id):
                let id = id == state.selectedPod ? nil : id
                state.selectedPod = id
                return stopLogs(&state)

            case let .selectService(id):
                state.selectedService = id == state.selectedService ? nil : id
                return .none

            case let .setPodTab(tab):
                guard tab != state.podTab, let pod = state.podDetail, let machine = state.machine else { return .none }
                state.podTab = tab
                guard tab == .logs else { return stopLogs(&state) }
                state.logs = Logs(podID: pod.id)
                let kube = kube
                return .run { send in
                    do {
                        for try await line in kube.logs(machine, pod.namespace, pod.name, nil) { await send(.logLine(line)) }
                        await send(.logsEnded(pod.id))
                    } catch is CancellationError {
                    } catch {
                        await send(.logsEnded(pod.id))
                    }
                }.cancellable(id: CancelID.logs, cancelInFlight: true)

            case let .logLine(line):
                guard state.logs != nil else { return .none }
                state.logs?.lines.append(line)
                if let count = state.logs?.lines.count, count > 5000 { state.logs?.lines.removeFirst(count - 5000) }
                return .none

            case .logsEnded:
                return .none

            case .deleteTapped:
                guard let id = state.selectedPod else { return .none }
                state.pendingDelete = id
                return .none

            case .deleteCancelled:
                state.pendingDelete = nil
                return .none

            case .deleteConfirmed:
                guard let id = state.pendingDelete, let pod = state.pods.first(where: { $0.id == id }), let machine = state.machine else {
                    state.pendingDelete = nil
                    return .none
                }
                state.pendingDelete = nil
                let kube = kube
                return .run { send in
                    do {
                        try await kube.delete(machine, .pod, pod.namespace, pod.name)
                        await send(.deleted(pod.id, .success(pod.name)))
                    } catch {
                        await send(.deleted(pod.id, .failure(DeskError.wrap(error))))
                    }
                }

            case let .deleted(id, .success(name)):
                state.pods.removeAll { $0.id == id }
                var effects: [Effect<Action>] = []
                if state.selectedPod == id { state.selectedPod = nil; effects.append(stopLogs(&state)) }
                effects.append(showToast(&state, "Deleted pod \(name)"))
                return .merge(effects)

            case let .deleted(_, .failure(error)):
                return showToast(&state, "Could not delete the pod: \(error.message)")

            case let .openService(id, port):
                guard let service = state.services.first(where: { $0.id == id }), let machine = state.machine else { return .none }
                guard let remote = port ?? service.ports.first(where: { $0.proto == "TCP" })?.port else {
                    return showToast(&state, "\(service.name) has no TCP port to open")
                }
                let host = host
                if let existing = state.forwards.first(where: { $0.machine == machine && $0.namespace == service.namespace && $0.service == service.name && $0.remotePort == remote }) {
                    return .run { _ in await host.openURL(Self.url(existing.localPort)) }
                }
                let kube = kube
                return .run { send in
                    do {
                        let forward = try await kube.portForward(machine, service.namespace, service.name, remote, nil)
                        await send(.forwarded(.success(forward)))
                        await host.openURL(Self.url(forward.localPort))
                    } catch {
                        await send(.forwarded(.failure(DeskError.wrap(error))))
                    }
                }

            case let .forwarded(.success(forward)):
                state.forwards.append(forward)
                return showToast(&state, "Forwarding localhost:\(forward.localPort) to \(forward.service):\(forward.remotePort)")

            case let .forwarded(.failure(error)):
                return showToast(&state, "Could not open the service: \(error.message)")

            case .enableTapped:
                guard let machine = state.machine else { return .none }
                let navigator = navigator
                return .run { _ in navigator.open(Self.enableRequest(machine: machine)) }

            case let .openSelection(selection):
                let parts = selection.split(separator: "/", maxSplits: 1).map(String.init)
                guard parts.count == 2 else { return .none }
                switch parts[0] {
                case "pods": state.section = .pods; state.selectedPod = parts[1]
                case "services": state.section = .services; state.selectedService = parts[1]
                default: break
                }
                return .none

            case .dismissToast:
                state.toast = nil
                return .none

            case let .menuCommand(id):
                switch id {
                case "kubernetes-refresh": return startLoad(&state, state.machine)
                case "kubernetes-pods": return .send(.selectSection(.pods))
                case "kubernetes-services": return .send(.selectSection(.services))
                case "kubernetes-logs": return state.section == .pods && state.podDetail != nil ? .send(.setPodTab(.logs)) : .none
                case "kubernetes-delete": return state.section == .pods && state.podDetail != nil ? .send(.deleteTapped) : .none
                default: return .none
                }
            }
        }
    }

    static func url(_ port: Int) -> URL { URL(string: "http://localhost:\(port)")! }

    private func startLoad(_ state: inout State, _ machine: String?) -> Effect<Action> {
        state.loadedMachine = machine
        guard let machine else {
            state.load = .failed(DeskError(.machineNotFound, "No machine is selected", recovery: "Choose a machine in the title row"))
            return .none
        }
        state.load = .loading
        let kube = kube
        return .run { send in
            do {
                async let namespaces = kube.namespaces(machine)
                async let pods = kube.pods(machine, nil)
                async let services = kube.services(machine, nil)
                async let forwards = kube.portForwards()
                let snapshot = try await Snapshot(namespaces: namespaces, pods: pods, services: services, forwards: forwards.filter { $0.machine == machine })
                await send(.loaded(.success(snapshot)))
            } catch {
                await send(.loaded(.failure(DeskError.wrap(error))))
            }
        }
    }

    private func stopLogs(_ state: inout State) -> Effect<Action> {
        state.logs = nil
        state.podTab = .info
        return .cancel(id: CancelID.logs)
    }

    private func showToast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        let clock = clock
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.dismissToast)
        }.cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
