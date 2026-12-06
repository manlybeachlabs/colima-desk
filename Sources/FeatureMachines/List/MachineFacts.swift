import CastleDesign
import DeskKit
import Foundation

/// The words and shapes of one machine row, as plain values (so tests read them without a view).
public struct MachineRowFacts: Equatable, Sendable {
    public var name: String
    public var word: String
    public var shape: StatusShape
    /// The line under the name: runtime, architecture, CPU, memory, disk; while busy the latest progress line; on an error the error.
    public var line: String
    public var warns: Bool
    public var fraction: Double?
    public var isBusy: Bool
    public var kubernetes: Bool
    public var dockerContext: Bool

    public init(_ machine: Machine, operation: DeskOperation?, dockerContext: Bool, error: String? = nil, now: Date? = nil) {
        name = machine.name
        let working = machine.status.isBusy || (operation.map { !$0.state.isFinished } ?? false)
        isBusy = working
        kubernetes = machine.kubernetes
        self.dockerContext = dockerContext
        switch machine.status {
        case .running: (word, shape) = ("Running", .dot)
        case .stopped: (word, shape) = ("Stopped", .ring)
        case .starting: (word, shape) = ("Starting…", .arc)
        case .stopping: (word, shape) = ("Stopping…", .arc)
        case .error: (word, shape) = ("Error", .triangle)
        }
        // The busy word names what runs (never a bare "Working…", T4).
        if working, let operation, !operation.state.isFinished { (word, shape) = (Self.busyWord(operation.kind), .arc) }
        else if working, !machine.status.isBusy { (word, shape) = ("Starting…", .arc) }
        fraction = working ? operation?.fraction : nil
        let facts = Self.facts(machine)
        if let error {
            line = error
            warns = true
        } else if working, let current = operation?.steps.first(where: { $0.status == .running }) {
            // The step in words (§5), e.g. "Starting Docker…"; Colima's own line stays in the sheet.
            let words = current.step == .download && operation?.fraction != nil
                ? "\(current.step.runningTitle) \(Int(((operation?.fraction ?? 0) * 100).rounded()))%" : current.step.runningTitle
            // With a ticking clock the time so far: "Starting Docker… 0:42".
            line = now.flatMap { now in operation.map { "\(words) \(ElapsedText.format(now.timeIntervalSince($0.started)))" } } ?? words
            warns = false
        } else if working, let last = operation?.progress.last {
            line = Self.cleanProgress(last)
            warns = false
        } else if machine.status == .error {
            line = "Colima reports a problem with this machine"
            warns = true
        } else {
            line = facts
            warns = false
        }
    }

    /// The row's accessibility value: its status word, "docker commands use this machine" on docker's machine, "Kubernetes" when on.
    public static func accessibilityValue(_ facts: MachineRowFacts) -> String {
        ([facts.word] + (facts.dockerContext ? ["docker commands use this machine"] : []) + (facts.kubernetes ? ["Kubernetes"] : [])).joined(separator: ", ")
    }

    /// The word of a running operation: "Creating…", "Starting…", "Stopping…", "Restarting…", "Applying changes…", "Deleting…".
    public static func busyWord(_ kind: DeskOperation.Kind) -> String {
        switch kind {
        case .create: "Creating…"
        case .start: "Starting…"
        case .stop: "Stopping…"
        case .restart: "Restarting…"
        case .edit: "Applying changes…"
        case .delete: "Deleting…"
        case .pull: "Pulling…"
        case .prune: "Cleaning up…"
        }
    }

    /// "Docker · aarch64 · 2 CPU · 4 GB · 100 GB"
    public static func facts(_ machine: Machine) -> String {
        [machine.runtime.rawValue.capitalized, machine.arch, "\(machine.cpus) CPU", PlainSize.memory(machine.memoryBytes), PlainSize.wholeDisk(Int(machine.diskBytes >> 30))].joined(separator: " · ")
    }

    /// Drops Colima's `INFO[0000] ` prefix from a progress line.
    public static func cleanProgress(_ line: String) -> String {
        guard let close = line.firstIndex(of: "]"), line.hasPrefix("INFO") || line.hasPrefix("WARN") || line.hasPrefix("ERRO") else { return line }
        return String(line[line.index(after: close)...]).trimmingCharacters(in: .whitespaces)
    }
}

extension MachinesFeature.State {
    public func rowFacts(_ machine: Machine) -> MachineRowFacts {
        var operation = operations[machine.name]
        // A create the page runs that the queue has not reported yet still reads "Creating…" (placeholder row, T9).
        if creating[machine.name] != nil, operation == nil || operation?.state.isFinished == true {
            operation = DeskOperation(kind: .create, machine: machine.name, state: .queued)
        }
        var facts = MachineRowFacts(machine, operation: operation, dockerContext: dockerContextMachine == machine.name, error: rowErrors[machine.name], now: now)
        if isPlaceholder(machine.name), operation?.progress.isEmpty ?? true { facts.line = "Getting ready…" }
        return facts
    }

    public var subtitle: String {
        switch load {
        case .loading: return "Loading"
        case .notInstalled: return "Colima is not installed"
        case .failed: return "Cannot read the machines"
        case .loaded:
            if machines.isEmpty { return "No machines" }
            return "\(machines.count) \(machines.count == 1 ? "machine" : "machines") · \(runningCount) running"
        }
    }
}
