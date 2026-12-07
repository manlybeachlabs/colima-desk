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
    /// The engine badge: "Krunkit", "VZ", "QEMU" (D-039).
    public var engine: String
    /// The Docker, engine and K8s badges show only while nothing runs: while a machine is created, started or changed the row's line (the
    /// step and its time) keeps the width, as OrbStack's row shows only its progress (the line was cut to "Starting machine……" at 1040).
    public var showsBadges: Bool { !isBusy }

    public init(_ machine: Machine, operation: DeskOperation?, dockerContext: Bool, error: String? = nil, now: Date? = nil) {
        name = machine.name
        let working = machine.status.isBusy || (operation.map { !$0.state.isFinished } ?? false)
        isBusy = working
        kubernetes = machine.kubernetes
        engine = EngineWords.badge(machine.vmType)
        self.dockerContext = dockerContext
        switch machine.status {
        case .running: (word, shape) = ("Running", .dot)
        case .stopped: (word, shape) = ("Stopped", .ring)
        case .starting: (word, shape) = ("Starting…", .arc)
        case .stopping: (word, shape) = ("Stopping…", .arc)
        case .error: (word, shape) = ("Error", .triangle)
        }
        // The busy word names what runs (never a bare "Working…", T4).
        if working, let operation, !operation.state.isFinished {
            // A restart to turn Kubernetes on or off reads as the restart it is (T3).
            (word, shape) = (operation.kind == .edit && operation.purpose != nil ? "Restarting…" : Self.busyWord(operation.kind), .arc)
        }
        else if working, !machine.status.isBusy { (word, shape) = ("Starting…", .arc) }
        fraction = working ? operation?.fraction : nil
        let facts = Self.facts(machine)
        if let error {
            line = error
            warns = true
        } else if working, let current = operation?.steps.first(where: { $0.status == .running }) {
            // Short words (the column is narrow; the full sentence is in the step view), e.g. "Starting Docker…", "Downloading 120 MB".
            let words: String
            if current.step == .download, operation?.unpacking == true { words = "Unpacking image…" }
            else if current.step == .download, let bytes = operation?.downloadedBytes { words = DownloadAmount.short(bytes) }
            else if current.step == .download, let fraction = operation?.fraction { words = "Downloading \(Int((fraction * 100).rounded()))%" }
            else if current.step == .kubernetesDownload, let bytes = operation?.downloadedBytes { words = KubernetesDownload.short(bytes) }
            else if current.step == .vm, operation?.kind == .edit || operation?.kind == .restart { words = "Restarting machine…" }
            else { words = current.step.shortTitle }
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

    /// The row's accessibility value: its status word, "docker commands use this machine" on docker's machine, "Kubernetes" when on, then the
    /// engine ("Krunkit engine").
    public static func accessibilityValue(_ facts: MachineRowFacts) -> String {
        ([facts.word] + (facts.dockerContext ? ["docker commands use this machine"] : []) + (facts.kubernetes ? ["Kubernetes"] : [])
            + ["\(facts.engine) engine"]).joined(separator: ", ")
    }

    /// The engine of a badge word.
    public static func vmType(_ badge: String) -> VMType { VMType.allCases.first { EngineWords.badge($0) == badge } ?? .vz }

    /// The word of a running operation: "Creating…", "Starting…", "Stopping…", "Restarting…", "Applying…", "Deleting…" (short: the row's
    /// line beside it names the step and its time; the sheet's button says "Applying changes…").
    public static func busyWord(_ kind: DeskOperation.Kind) -> String {
        switch kind {
        case .create: "Creating…"
        case .start: "Starting…"
        case .stop: "Stopping…"
        case .restart: "Restarting…"
        case .edit: "Applying…"
        case .delete: "Deleting…"
        case .pull: "Pulling…"
        case .prune: "Cleaning up…"
        }
    }

    /// The config being created: "Docker · 2 CPU · 4 GB · 100 GB" (never Colima's early report, item 4).
    public static func facts(_ config: MachineConfig) -> String {
        [config.runtime.rawValue.capitalized, "\(config.cpus) CPU", PlainSize.memory(Int64(config.memoryGiB * Double(1 << 30))), PlainSize.wholeDisk(config.diskGiB)]
            .joined(separator: " · ")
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
        let machine = shown(machine)
        // Past Colima's `done` the operation is over for the page: the row reads Running with its facts (item 5).
        var operation = doneEdge[machine.name] == nil ? operations[machine.name] : nil
        // A create the page runs that the queue has not reported yet still reads "Creating…" (placeholder row, T9).
        if doneEdge[machine.name] == nil, creating[machine.name] != nil, operation == nil || operation?.state.isFinished == true {
            operation = DeskOperation(kind: .create, machine: machine.name, state: .queued)
        }
        var facts = MachineRowFacts(machine, operation: operation, dockerContext: dockerContextMachine == machine.name, error: rowErrors[machine.name], now: now)
        if isPlaceholder(machine.name), operation?.progress.isEmpty ?? true, !(operation?.steps.contains { $0.status == .running } ?? false) {
            facts.line = "Getting ready…"
        }
        return facts
    }

    public var subtitle: String {
        switch load {
        case .loading: return "Loading"
        case .notInstalled: return "Colima is not installed"
        case .failed: return "Cannot read the machines"
        case .loaded:
            let all = rows
            if all.isEmpty { return "No machines" }
            let count = "\(all.count) \(all.count == 1 ? "machine" : "machines")"
            // A create shows from the press: "1 machine · creating default" (never "No machines" for the 2 minutes of a first create).
            let creating = creatingNames
            guard creating.isEmpty else { return count + (runningCount > 0 ? " · \(runningCount) running" : "") + " · creating " + creating.joined(separator: ", ") }
            return "\(count) · \(runningCount) running"
        }
    }
}
