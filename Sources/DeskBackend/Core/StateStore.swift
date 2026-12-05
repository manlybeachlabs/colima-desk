import DeskKit
import Foundation

/// What the backend knows about one machine: the machine itself and, while it runs, its Docker objects and pods.
public struct MachineState: Equatable, Sendable {
    public var machine: Machine
    public var containers: [Container]
    public var images: [ContainerImage]
    public var volumes: [Volume]
    public var networks: [Network]
    public var pods: [Pod]
    /// Why the objects are missing or stale (machine not running, Docker unreachable); nil when the last refresh worked.
    public var problem: DeskError?
    /// When the objects were last read.
    public var refreshed: Date?

    public init(machine: Machine, containers: [Container] = [], images: [ContainerImage] = [], volumes: [Volume] = [], networks: [Network] = [],
                pods: [Pod] = [], problem: DeskError? = nil, refreshed: Date? = nil) {
        self.machine = machine
        self.containers = containers
        self.images = images
        self.volumes = volumes
        self.networks = networks
        self.pods = pods
        self.problem = problem
        self.refreshed = refreshed
    }
}

/// Everything the backend knows, in one value.
public struct BackendState: Equatable, Sendable {
    /// Machines in Colima's order.
    public var machines: [Machine] = []
    public var byName: [String: MachineState] = [:]
    /// Why the machine list is missing (Colima not installed, `colima list` failed).
    public var problem: DeskError?
    /// When the machine list was last read.
    public var refreshed: Date?

    public init() {}

    public subscript(machine name: String) -> MachineState? { byName[name] }
}

/// The state store: one BackendState, changed only through its methods, published to every listener on each change.
public actor StateStore {
    public private(set) var state = BackendState()
    private var listeners: [UUID: AsyncStream<BackendState>.Continuation] = [:]

    public init() {}

    /// The state now and on every change, until the listener stops.
    public nonisolated func updates() -> AsyncStream<BackendState> {
        let (stream, continuation) = AsyncStream.makeStream(of: BackendState.self, bufferingPolicy: .bufferingNewest(1))
        let id = UUID()
        Task { await self.listen(id, continuation) }
        continuation.onTermination = { _ in Task { await self.unlisten(id) } }
        return stream
    }

    private func listen(_ id: UUID, _ continuation: AsyncStream<BackendState>.Continuation) {
        listeners[id] = continuation
        continuation.yield(state)
    }

    private func unlisten(_ id: UUID) { listeners[id] = nil }

    private func change(_ body: (inout BackendState) -> Void) {
        let old = state
        body(&state)
        guard state != old else { return }
        for listener in listeners.values { listener.yield(state) }
    }

    // MARK: Machines

    /// Replaces the machine list; machines that are gone drop out, new ones get an empty state; a machine that stopped loses its objects.
    public func setMachines(_ machines: [Machine], at time: Date = Date()) {
        change { state in
            state.machines = machines
            state.problem = nil
            state.refreshed = time
            var byName: [String: MachineState] = [:]
            for machine in machines {
                var entry = state.byName[machine.name] ?? MachineState(machine: machine)
                entry.machine = machine
                if machine.status != .running && !machine.status.isBusy {
                    entry = MachineState(machine: machine, problem: .machineNotRunning(machine.name), refreshed: time)
                }
                byName[machine.name] = entry
            }
            state.byName = byName
        }
    }

    /// Updates one machine (from `colima status`), adding it when new.
    public func setMachine(_ machine: Machine) {
        change { state in
            if let index = state.machines.firstIndex(where: { $0.name == machine.name }) {
                state.machines[index] = machine
            } else {
                state.machines.append(machine)
            }
            var entry = state.byName[machine.name] ?? MachineState(machine: machine)
            entry.machine = machine
            state.byName[machine.name] = entry
        }
    }

    /// Shows a machine as starting or stopping while its operation runs.
    public func setStatus(_ status: MachineStatus, of name: String) {
        change { state in
            guard let index = state.machines.firstIndex(where: { $0.name == name }) else { return }
            state.machines[index].status = status
            state.byName[name]?.machine.status = status
        }
    }

    public func removeMachine(_ name: String) {
        change { state in
            state.machines.removeAll { $0.name == name }
            state.byName[name] = nil
        }
    }

    public func setProblem(_ problem: DeskError?) {
        change { $0.problem = problem }
    }

    // MARK: Objects of a machine

    public func setContainers(_ containers: [Container], of name: String, at time: Date = Date()) {
        update(name, time) { $0.containers = containers }
    }

    public func setImages(_ images: [ContainerImage], of name: String, at time: Date = Date()) {
        update(name, time) { $0.images = images }
    }

    public func setVolumes(_ volumes: [Volume], of name: String, at time: Date = Date()) {
        update(name, time) { $0.volumes = volumes }
    }

    public func setNetworks(_ networks: [Network], of name: String, at time: Date = Date()) {
        update(name, time) { $0.networks = networks }
    }

    public func setPods(_ pods: [Pod], of name: String, at time: Date = Date()) {
        update(name, time) { $0.pods = pods }
    }

    /// Records why the objects of a machine could not be read, and empties them when the machine is not running.
    public func setProblem(_ problem: DeskError?, of name: String, at time: Date = Date()) {
        change { state in
            guard var entry = state.byName[name] else { return }
            entry.problem = problem
            entry.refreshed = time
            if problem?.code == .machineNotRunning {
                entry = MachineState(machine: entry.machine, problem: problem, refreshed: time)
            }
            state.byName[name] = entry
        }
    }

    private func update(_ name: String, _ time: Date, _ body: (inout MachineState) -> Void) {
        change { state in
            guard var entry = state.byName[name] else { return }
            body(&entry)
            entry.problem = nil
            entry.refreshed = time
            state.byName[name] = entry
        }
    }
}
