// Copyright (c) 2026 Miro Hudak. MIT License. From colima-desktop (github.com/mx0r/colima-desktop), adapted for Colima Desk.
import DeskEngine
import DeskKit
import Foundation

/// How often the backend asks Colima, and how long it waits after a Docker event before it reads the containers again.
/// Shape after colima-desktop's AppStore tiers and colima-ui's poller: fast while someone looks, slow otherwise, every second during
/// an operation.
public struct PollPolicy: Equatable, Sendable {
    /// While a window (or the menu) is open. Same default as Settings' refresh interval (DeskSettings.refreshSeconds).
    public var active: Duration
    /// With no window open.
    public var idle: Duration
    /// While an operation runs.
    public var operating: Duration
    /// Quiet time after the last Docker event of a burst before the store refreshes.
    public var eventDebounce: Duration
    /// Between machine usage samples (StatsClient.machine) and container stats ticks (StatsClient.all).
    public var usage: Duration
    /// How long a machine read from the store counts as fresh for resolving its socket.
    public var fresh: Duration

    public init(active: Duration = .seconds(5), idle: Duration = .seconds(30), operating: Duration = .seconds(1),
                eventDebounce: Duration = .milliseconds(200), usage: Duration = .seconds(3), fresh: Duration = .seconds(2)) {
        self.active = active
        self.idle = idle
        self.operating = operating
        self.eventDebounce = eventDebounce
        self.usage = usage
        self.fresh = fresh
    }

    public static let standard = PollPolicy()
}

/// The in-process backend: a state store per machine, a poller and the Docker event intake that keep it fresh, an operation queue
/// (one operation at a time per machine, with progress and cancel), and the live implementations of every DeskKit client
/// (`Live/<Client>+Live.swift`). Built on the adapter ports, so tests and `cdesk` can run it on fake ports or the fake Colima.
public actor Backend {
    public nonisolated let colima: (any ColimaPort)?
    /// Makes the Docker port of a machine's socket path.
    public nonisolated let docker: (@Sendable (_ socketPath: String) -> any DockerPort)?
    public nonisolated let kube: (any KubePort)?
    public nonisolated let system: (any SystemPort)?
    public nonisolated let policy: PollPolicy
    /// Which engines new machines may use (D-039): read once per run, again on a Retry or after Install Krunkit.
    public nonisolated let engines: EngineCapabilityCache?

    /// Everything the backend knows; listen with `store.updates()`.
    public nonisolated let store = StateStore()
    /// Start, stop, create, delete, pull, prune: one at a time per machine.
    public nonisolated let queue = DeskOperationQueue()

    private let flight = SingleFlight()
    private var dockerPorts: [String: any DockerPort] = [:]
    /// `colima status` of each running machine, read once while it runs: `colima list` has no socket, Kubernetes, VM or mount type.
    private var details: [String: Machine] = [:]
    private var viewers: Set<String> = []
    private var pollTask: Task<Void, Never>?
    /// The refresh interval chosen in Settings; nil → `policy.active`.
    private var refreshOverride: Duration?
    private var sleepTask: Task<Void, any Error>?
    private var eventTasks: [String: Task<Void, Never>] = [:]
    /// Which follow of a machine is current: a cancelled old task finishing late must not drop its successor.
    private var eventTokens: [String: UUID] = [:]
    private var debounceTasks: [String: Task<Void, Never>] = [:]
    private var portForwards: [String: PortForward] = [:]
    /// Polls done so far (tests read it).
    public private(set) var pollCount = 0

    public init(colima: (any ColimaPort)? = nil, docker: (@Sendable (_ socketPath: String) -> any DockerPort)? = nil, kube: (any KubePort)? = nil,
                system: (any SystemPort)? = nil, policy: PollPolicy = .standard, engines: EngineCapabilityCache? = nil) {
        self.engines = engines
        self.colima = colima
        self.docker = docker
        self.kube = kube
        self.system = system
        self.policy = policy
    }

    /// The Docker port factory of the live app: the composed adapters of DeskEngine on the socket.
    public static let liveDocker: @Sendable (String) -> any DockerPort = { LiveDockerPort(socketPath: $0) }

    /// Every live client over this backend.
    public nonisolated var clients: DeskClients {
        DeskClients(machines: .live(backend: self), containers: .live(backend: self), exec: .live(backend: self), stats: .live(backend: self),
                    archive: .live(backend: self), images: .live(backend: self), volumes: .live(backend: self), networks: .live(backend: self),
                    kube: .live(backend: self), context: .live(backend: self), settings: .live(backend: self), system: .live(backend: self),
                    operations: .live(backend: self), engine: .live(backend: self), migration: .live(backend: self))
    }

    // MARK: Ports

    func colimaPort() throws(DeskError) -> any ColimaPort {
        guard let colima else { throw .colimaNotInstalled }
        return colima
    }

    func systemPort() throws(DeskError) -> any SystemPort {
        guard let system else { throw DeskError(.notBuiltYet, "The host adapter is not set up") }
        return system
    }

    func kubePort() throws(DeskError) -> any KubePort {
        guard let kube else { throw .kubectlMissing }
        return kube
    }

    /// The machine, from the store when read within `policy.fresh`, else from Colima. Throws machineNotFound.
    func machine(_ name: String) async throws(DeskError) -> Machine {
        let state = await store.state
        if let refreshed = state.refreshed, let machine = state.byName[name]?.machine,
           Date().timeIntervalSince(refreshed) < policy.fresh.seconds {
            return machine
        }
        let machines = try await refreshMachines()
        guard let machine = machines.first(where: { $0.name == name }) else { throw .machineNotFound(name) }
        return machine
    }

    /// The Docker port of a running Docker machine.
    func dockerPort(_ name: String) async throws(DeskError) -> any DockerPort {
        let machine = try await machine(name)
        guard machine.status == .running else { throw .machineNotRunning(name) }
        guard machine.runtime == .docker else { throw .notDocker(name, runtime: machine.runtime) }
        guard let docker else { throw .dockerUnreachable(name) }
        guard let socket = machine.dockerSocket else { throw .dockerUnreachable(name) }
        if let port = dockerPorts[socket] { return port }
        let port = docker(socket)
        dockerPorts[socket] = port
        return port
    }

    /// A listed machine with the facts only `colima status` has (socket, Kubernetes, VM and mount type, address), for a running machine.
    /// A failed status read leaves the listed machine as it is.
    private func detailed(_ machine: Machine, colima: any ColimaPort) async -> Machine {
        guard machine.status == .running else {
            details[machine.name] = nil
            return machine
        }
        if details[machine.name] == nil, let status = try? await colima.status(machine.name), status.status == .running {
            details[machine.name] = status
        }
        guard let status = details[machine.name] else { return machine }
        var merged = machine
        merged.dockerSocket = machine.dockerSocket ?? status.dockerSocket
        merged.kubernetes = machine.kubernetes || status.kubernetes
        merged.vmType = status.vmType
        merged.mountType = status.mountType
        merged.address = machine.address ?? status.address
        return merged
    }

    /// kubectl's context of a machine: `colima` for the default machine, `colima-<name>` for the others.
    public nonisolated static func kubeContext(of machine: String) -> String {
        ContextNames.context(forMachine: machine)
    }

    /// The kubectl port and context of a running machine with Kubernetes on.
    func kubeTarget(_ name: String) async throws(DeskError) -> (port: any KubePort, context: String) {
        let machine = try await machine(name)
        guard machine.status == .running else { throw .machineNotRunning(name) }
        guard machine.kubernetes else { throw .kubernetesOff(name) }
        return (try kubePort(), Self.kubeContext(of: name))
    }

    // MARK: Refresh

    /// Reads the machine list from Colima into the store.
    @discardableResult
    public func refreshMachines() async throws(DeskError) -> [Machine] {
        let colima = try colimaPort()
        do {
            var machines = try await deskErrors { try await colima.list() }
            for name in details.keys where !machines.contains(where: { $0.name == name }) { details[name] = nil }
            for index in machines.indices { machines[index] = await detailed(machines[index], colima: colima) }
            // A machine with an operation running shows its busy status, whatever Colima says in the middle of it.
            for operation in await queue.current where !operation.state.isFinished && operation.state == .running {
                guard let busy = MachineLifecycle.busyStatus(of: operation.kind),
                      let index = machines.firstIndex(where: { $0.name == operation.machine }) else { continue }
                machines[index].status = busy
            }
            await store.setMachines(machines)
            return machines
        } catch {
            await store.setProblem(error)
            throw error
        }
    }

    /// Reads everything of one machine into the store: the machine, then (when it runs) its containers, images, volumes, networks and
    /// pods. A machine that does not run is recorded with its problem, not thrown.
    public func refresh(machine name: String) async throws(DeskError) {
        let machines = try await refreshMachines()
        guard let machine = machines.first(where: { $0.name == name }) else { throw .machineNotFound(name) }
        guard machine.status == .running else {
            await store.setProblem(.machineNotRunning(name), of: name)
            return
        }
        let port: any DockerPort
        do {
            port = try await dockerPort(name)
        } catch {
            await store.setProblem(error, of: name)
            return
        }
        // Each list on its own: one that fails (an area not reachable) does not hide the others. The containers decide the problem.
        async let containers = Result<[Container], any Error> { try await port.containers() }
        async let images = Result<[ContainerImage], any Error> { try await port.images() }
        async let volumes = Result<[Volume], any Error> { try await port.volumes() }
        async let networks = Result<[Network], any Error> { try await port.networks() }
        let (c, i, v, n) = await (containers, images, volumes, networks)
        if case .success(let list) = i { await store.setImages(list, of: name) }
        if case .success(let list) = v { await store.setVolumes(list, of: name) }
        if case .success(let list) = n { await store.setNetworks(list, of: name) }
        switch c {
        case .success(let list): await store.setContainers(list, of: name)
        case .failure(let error): await store.setProblem(DeskError.backend(error), of: name)
        }
        if machine.kubernetes, let kube {
            if let pods = try? await kube.pods(context: Self.kubeContext(of: name), namespace: nil) {
                await store.setPods(pods, of: name)
            }
        }
    }

    /// Reads the containers of a running machine into the store (one read per burst of calls).
    public func refreshContainers(_ name: String) async {
        await flight.run("containers-\(name)") {
            do {
                let containers = try await self.dockerPort(name).containers()
                await self.store.setContainers(containers, of: name)
            } catch {
                await self.store.setProblem(DeskError.backend(error), of: name)
            }
        }
    }

    func refreshImages(_ name: String) async {
        if let images = try? await dockerPort(name).images() { await store.setImages(images, of: name) }
    }

    func refreshVolumes(_ name: String) async {
        if let volumes = try? await dockerPort(name).volumes() { await store.setVolumes(volumes, of: name) }
    }

    func refreshNetworks(_ name: String) async {
        if let networks = try? await dockerPort(name).networks() { await store.setNetworks(networks, of: name) }
    }

    // MARK: Poller

    /// A window, the menu or another viewer is showing state: poll fast while any viewer is there.
    public func beginLive(_ viewer: String = "window") {
        let wasIdle = viewers.isEmpty
        viewers.insert(viewer)
        if wasIdle { wake() }
    }

    public func endLive(_ viewer: String = "window") {
        viewers.remove(viewer)
    }

    /// The wait before the next poll: every second during an operation, every few seconds while someone looks, slowly otherwise.
    public func pollInterval() async -> Duration {
        if await queue.isActive() { return policy.operating }
        let active = refreshOverride ?? policy.active
        return viewers.isEmpty ? max(policy.idle, active) : active
    }

    /// Applies the Settings refresh interval (seconds between polls while someone looks) and wakes the poller.
    public func setRefresh(seconds: Double) {
        refreshOverride = seconds >= 1 ? .milliseconds(Int((seconds * 1000).rounded())) : nil
        wake()
    }

    /// Starts polling (and following the Docker events of running machines) until `stopPolling`.
    public func startPolling() {
        guard pollTask == nil else { return }
        pollTask = Task {
            // The standard policy follows Settings' refresh interval; a policy chosen by the caller (tests) is kept.
            if self.policy == .standard, let seconds = try? await self.system?.loadSettings().refreshSeconds { await self.setRefresh(seconds: seconds) }
            await self.pollLoop()
        }
    }

    public func stopPolling() {
        pollTask?.cancel()
        pollTask = nil
        sleepTask?.cancel()
        for task in eventTasks.values { task.cancel() }
        eventTasks = [:]
        for task in debounceTasks.values { task.cancel() }
        debounceTasks = [:]
    }

    /// Polls now instead of at the end of the current wait.
    public func wake() {
        sleepTask?.cancel()
    }

    private func pollLoop() async {
        while !Task.isCancelled {
            await pollOnce()
            let interval = await pollInterval()
            let sleeper = Task { try await Task.sleep(for: interval) }
            sleepTask = sleeper
            _ = await sleeper.result
        }
    }

    /// One poll: the machine list, then the containers of each running Docker machine and its event stream.
    public func pollOnce() async {
        pollCount += 1
        guard let machines = try? await refreshMachines() else { return }
        let running = Set(machines.filter { $0.status == .running && $0.runtime == .docker }.map(\.name))
        for (name, task) in eventTasks where !running.contains(name) {
            task.cancel()
            eventTasks[name] = nil
        }
        for name in running.sorted() where eventTasks[name] == nil { followEvents(name) }
        // One task per machine: an engine that does not answer holds up only its own refresh (and only until the request time limit).
        await withTaskGroup(of: Void.self) { group in
            for name in running.sorted() { group.addTask { await self.refreshContainers(name) } }
        }
    }

    /// True while the backend follows the Docker events of `name`.
    public func isFollowingEvents(_ name: String) -> Bool { eventTasks[name] != nil }

    private func followEvents(_ name: String) {
        let token = UUID()
        eventTokens[name] = token
        eventTasks[name] = Task {
            do {
                let port = try await self.dockerPort(name)
                for try await event in port.events() {
                    await self.received(event, on: name)
                }
            } catch {}
            // The stream ended or broke: forget it, the next poll follows it again.
            await self.eventsEnded(name, token: token)
        }
    }

    private func eventsEnded(_ name: String, token: UUID) {
        guard eventTokens[name] == token else { return }
        eventTokens[name] = nil
        eventTasks[name] = nil
    }

    private var pendingKinds: [String: Set<String>] = [:]

    /// Debounces a burst of events into one refresh of what they touched.
    func received(_ event: ContainerEvent, on name: String) {
        pendingKinds[name, default: []].insert(event.type)
        debounceTasks[name]?.cancel()
        let delay = policy.eventDebounce
        debounceTasks[name] = Task {
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled else { return }
            await self.flushEvents(name)
        }
    }

    private func flushEvents(_ name: String) async {
        let kinds = pendingKinds[name] ?? []
        pendingKinds[name] = nil
        debounceTasks[name] = nil
        if kinds.contains("container") || kinds.isEmpty { await refreshContainers(name) }
        if kinds.contains("image") { await refreshImages(name) }
        if kinds.contains("volume") { await refreshVolumes(name) }
        if kinds.contains("network") { await refreshNetworks(name) }
    }

    // MARK: Machine operations

    /// Runs a machine operation in the queue: checks it makes sense once its turn comes, shows the busy status, reads the machine list
    /// again when it ends.
    func machineOperation(_ kind: DeskOperation.Kind, _ name: String,
                          work: @escaping @Sendable (any ColimaPort, OperationReporter) async throws -> Void) async throws(DeskError) {
        let colima = try colimaPort()
        wake()
        defer { wake() }
        do {
            try await queue.run(kind, machine: name) { reporter in
                // Colima's own word (the store shows the busy status from here on).
                let machines = try await colima.list()
                let status = machines.first { $0.name == name }?.status
                if let refusal = MachineLifecycle.refusal(kind, machine: name, status: status) { throw refusal }
                // The store now shows the busy status (refreshMachines applies it to a machine with a running operation).
                _ = try? await self.refreshMachines()
                try await work(colima, reporter)
            }
        } catch {
            details[name] = nil
            _ = try? await refreshMachines()
            throw error
        }
        // An edit or restart may change what `colima status` says (Kubernetes, socket): read it again.
        details[name] = nil
        if kind == .delete {
            await store.removeMachine(name)
        }
        _ = try? await refreshMachines()
    }

    // MARK: Port forwards

    func addPortForward(_ forward: PortForward) { portForwards[forward.id] = forward }
    func removePortForward(_ id: String) { portForwards[id] = nil }
    /// The forwards that still run: one whose kubectl ended on its own is dropped (the adapter knows).
    /// Only the forwards known BEFORE the adapter is asked can be dropped: a forward that starts while this read waits (actor reentrancy) is
    /// added after the adapter answered, and dropping it lost a running forward on the real kubectl (kube-engine-S25, phase M5).
    func currentPortForwards() async -> [PortForward] {
        if let kube {
            let known = Set(portForwards.keys)
            let alive = Set(await kube.portForwards().map(\.id))
            for id in known where !alive.contains(id) { portForwards[id] = nil }
        }
        return portForwards.values.sorted { $0.localPort < $1.localPort }
    }

    /// Stops every port forward: call it when the app quits (kubectl would outlive it).
    public func stopAllPortForwards() async {
        await kube?.stopAllPortForwards()
        portForwards.removeAll()
    }
}

extension Duration {
    /// The duration in seconds.
    var seconds: Double {
        let parts = components
        return Double(parts.seconds) + Double(parts.attoseconds) / 1e18
    }
}
