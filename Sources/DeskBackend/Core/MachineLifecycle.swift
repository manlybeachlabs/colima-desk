// Copyright (c) 2026 Miro Hudak (colima-desktop, MIT). Adapted from VMLifecycle: the allowed-operation rules and target status,
// on Colima Desk's MachineStatus and DeskOperation.Kind; the queue does the "one operation at a time" part.
import DeskKit
import Foundation

/// Which machine operations make sense in which status, and the status each one aims for. Pure.
public enum MachineLifecycle {
    /// The status a machine has once the operation succeeded; nil when it is gone or unchanged.
    public static func targetStatus(of kind: DeskOperation.Kind) -> MachineStatus? {
        switch kind {
        case .start, .restart, .create, .edit: .running
        case .stop: .stopped
        case .delete, .pull, .prune: nil
        }
    }

    /// The status the store shows while the operation runs.
    public static func busyStatus(of kind: DeskOperation.Kind) -> MachineStatus? {
        switch kind {
        case .start, .restart, .create, .edit: .starting
        case .stop, .delete: .stopping
        case .pull, .prune: nil
        }
    }

    /// Whether `kind` may run on a machine in `status` (nil: the machine does not exist).
    public static func isAllowed(_ kind: DeskOperation.Kind, status: MachineStatus?) -> Bool {
        guard let status else { return kind == .create }
        switch kind {
        case .create: return false
        case .start: return status == .stopped || status == .error
        case .stop: return status == .running || status == .error || status.isBusy
        case .restart: return status == .running
        case .edit, .delete: return true
        case .pull, .prune: return status == .running
        }
    }

    /// The error for an operation that is not allowed, in plain words; nil when it is allowed.
    public static func refusal(_ kind: DeskOperation.Kind, machine: String, status: MachineStatus?) -> DeskError? {
        if isAllowed(kind, status: status) { return nil }
        guard let status else { return .machineNotFound(machine) }
        switch kind {
        case .create: return DeskError(.machineExists, "A machine named \(machine) already exists", recovery: "Choose another name")
        case .start: return DeskError(.invalidInput, "Machine \(machine) is already \(status.rawValue)")
        case .stop: return DeskError(.invalidInput, "Machine \(machine) is already stopped")
        default: return .machineNotRunning(machine)
        }
    }
}
