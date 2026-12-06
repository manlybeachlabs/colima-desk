import ComposableArchitecture
import Foundation

/// One truth for "is the picked machine's Docker on", for every Docker and Kubernetes page, the Commands page and the menu bar.
/// `.unknown` until the shell's first machines read: pages show nothing then (no Loading, no "No machine running").
public enum EngineState: Equatable, Hashable, Sendable {
    case unknown
    /// Colima is not installed.
    case noColima
    /// Colima is installed and has no machine.
    case noMachine
    /// The picked machine is stopped; `otherRunning` names another machine that runs, if any.
    case stopped(machine: String, otherRunning: String?)
    case starting(machine: String, progress: OperationProgress)
    case creating(machine: String, progress: OperationProgress)
    case startFailed(machine: String, progress: OperationProgress)
    case running(machine: String)
    /// The machines could not be read (Colima answered with an error): pages show the error, never nothing.
    case unavailable(DeskError)

    /// The machine the state is about.
    public var machine: String? {
        switch self {
        case .unknown, .noColima, .noMachine, .unavailable: nil
        case let .stopped(machine, _), let .starting(machine, _), let .creating(machine, _), let .startFailed(machine, _), let .running(machine): machine
        }
    }

    public var isRunning: Bool {
        if case .running = self { return true }
        return false
    }

    /// Starting or creating: the page keeps the engine-off layout with the step line.
    public var isBusy: Bool {
        switch self {
        case .starting, .creating: true
        default: false
        }
    }

    /// The progress of a start, create or failed start.
    public var progress: OperationProgress? {
        switch self {
        case let .starting(_, p), let .creating(_, p), let .startFailed(_, p): p
        default: nil
        }
    }

    /// The state from what the shell knows.
    /// - Parameters:
    ///   - machines: the last machines read; nil before the first read (or when it failed for another reason than "not installed").
    ///   - loadError: the error of the last read, if it failed.
    ///   - selected: the picked machine.
    ///   - operations: the backend operations (running and recently finished).
    ///   - now: for the progress's time so far.
    public static func derive(machines: [Machine]?, loadError: DeskError? = nil, selected: String?, operations: [DeskOperation], now: Date) -> EngineState {
        if let loadError { return loadError.code == .colimaNotInstalled ? .noColima : .unavailable(loadError) }
        guard let machines else { return .unknown }
        let active = operations.filter { !$0.state.isFinished }
        // A create of the picked machine, or of any machine while none is listed (the first machine, before Colima lists it).
        let target = selected.flatMap { name in machines.contains { $0.name == name } ? name : nil }
        if let create = active.last(where: { $0.kind == .create && ($0.machine == target || target == nil) }) {
            return .creating(machine: create.machine, progress: OperationProgress(create, now: now))
        }
        guard let name = target, let machine = machines.first(where: { $0.name == name }) else {
            return machines.isEmpty ? .noMachine : .unknown
        }
        let startKinds: Set<DeskOperation.Kind> = [.start, .restart, .edit]
        if let start = active.last(where: { startKinds.contains($0.kind) && $0.machine == name }) {
            return .starting(machine: name, progress: OperationProgress(start, now: now))
        }
        switch machine.status {
        case .running:
            return .running(machine: name)
        case .starting:
            return .starting(machine: name, progress: OperationProgress(DeskOperation(kind: .start, machine: name, state: .running, started: now), now: now))
        case .stopped, .stopping, .error:
            // The latest operation on the machine failed to start it: say so with Colima's words.
            if let last = operations.last(where: { $0.machine == name }), last.state == .failed, startKinds.contains(last.kind) || last.kind == .create {
                return .startFailed(machine: name, progress: OperationProgress(last, now: now))
            }
            let other = machines.first { $0.name != name && $0.status == .running }?.name
            return .stopped(machine: name, otherRunning: other)
        }
    }
}

extension SharedKey where Self == InMemoryKey<EngineState>.Default {
    /// The picked machine's engine state: `@Shared(.engineState) var engine: EngineState`. Written by the shell only.
    public static var engineState: Self {
        Self[.inMemory("engineState"), default: .unknown]
    }
}
