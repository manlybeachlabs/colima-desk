import Foundation

/// One step of creating or starting a Colima machine, in the order `colima start` prints them.
/// The words are the app's one voice for these steps (machine create sheet, Machines row, first run, menu bar, engine-off pages).
public enum MachineStep: String, Codable, Sendable, CaseIterable {
    case download, vm, docker, kubernetes, dockerCommands

    /// The step's label in a list of steps.
    public var title: String {
        switch self {
        case .download: "Download Linux image"
        case .vm: "Start the machine"
        case .docker: "Start Docker"
        case .kubernetes: "Start Kubernetes"
        case .dockerCommands: "Set up docker commands"
        }
    }

    /// The step while it runs.
    public var runningTitle: String {
        switch self {
        case .download: "Downloading the Linux image (about 300 MB)…"
        case .vm: "Starting the machine…"
        case .docker: "Starting Docker…"
        case .kubernetes: "Starting Kubernetes…"
        case .dockerCommands: "Setting up docker commands…"
        }
    }

    /// Short words for a Machines row (the list column is narrow; the full sentence is in the step view).
    public var shortTitle: String {
        switch self {
        case .download: "Downloading image…"
        case .vm: "Starting machine…"
        case .docker: "Starting Docker…"
        case .kubernetes: "Starting Kubernetes…"
        case .dockerCommands: "Setting up docker…"
        }
    }

    /// The step once done; the docker commands step names the machine they now use.
    public func doneTitle(machine: String) -> String {
        switch self {
        case .download: "Linux image ready"
        case .vm: "Machine started"
        case .docker: "Docker running"
        case .kubernetes: "Kubernetes running"
        case .dockerCommands: "docker commands use \(machine)"
        }
    }
}

/// One step of an operation with its status and times.
public struct OperationStep: Equatable, Hashable, Codable, Sendable {
    public enum Status: String, Codable, Sendable, CaseIterable {
        case waiting, running, done, failed
    }

    public var step: MachineStep
    public var status: Status
    public var started: Date?
    public var finished: Date?

    public init(step: MachineStep, status: Status = .waiting, started: Date? = nil, finished: Date? = nil) {
        self.step = step
        self.status = status
        self.started = started
        self.finished = finished
    }
}

/// What a person sees of a running (or just failed) operation: its title, steps, the current one, Colima's latest line, the time so far.
/// Built from a `DeskOperation` at a moment; views that tick the time use `started` with their own clock.
public struct OperationProgress: Equatable, Hashable, Sendable {
    public var kind: DeskOperation.Kind
    public var machine: String
    /// "Creating default", "Starting default", "Applying changes to default".
    public var title: String
    public var steps: [OperationStep]
    /// Colima's latest line, as printed.
    public var lastLine: String?
    /// 0...1 when known (the download).
    public var fraction: Double?
    public var started: Date
    /// Seconds from `started` to the moment the progress was built.
    public var elapsed: TimeInterval
    public var error: DeskError?

    public init(_ op: DeskOperation, now: Date) {
        kind = op.kind
        machine = op.machine
        title = Self.title(op.kind, machine: op.machine, subject: op.subject)
        steps = op.steps
        lastLine = op.progress.last(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty })
        fraction = op.fraction
        started = op.started
        elapsed = max(0, now.timeIntervalSince(op.started))
        error = op.error
    }

    /// The step that runs now.
    public var current: OperationStep? { steps.first { $0.status == .running } }

    /// The step that failed, if any.
    public var failedStep: MachineStep? { steps.first { $0.status == .failed }?.step }

    /// 1-based number of the current (or failed) step, for "step 2 of 4".
    public var stepNumber: Int? {
        steps.firstIndex { $0.status == .running || $0.status == .failed }.map { $0 + 1 }
    }

    /// "step 2 of 4 · 0:50"; only the time when there are no steps.
    public var footer: String {
        let time = ElapsedText.format(elapsed)
        guard let n = stepNumber else { return time }
        return "step \(n) of \(steps.count) · \(time)"
    }

    /// One line for a row or a page: the current step's running words and the time, e.g. "Starting Docker… 0:42"; without steps, the busy word.
    public var line: String {
        let time = ElapsedText.format(elapsed)
        if let current { return "\(current.step.runningTitle) \(time)" }
        return "\(Self.busyWord(kind)) \(time)"
    }

    /// The title of an operation.
    public static func title(_ kind: DeskOperation.Kind, machine: String, subject: String? = nil) -> String {
        switch kind {
        case .create: "Creating \(machine)"
        case .start: "Starting \(machine)"
        case .edit: "Applying changes to \(machine)"
        case .restart: "Restarting \(machine)"
        case .stop: "Stopping \(machine)"
        case .delete: "Deleting \(machine)"
        case .pull: "Pulling \(subject ?? "image")"
        case .prune: "Cleaning up \(machine)"
        }
    }

    /// The busy word of a Machines row: "Creating…", "Starting…".
    public static func busyWord(_ kind: DeskOperation.Kind) -> String {
        switch kind {
        case .create: "Creating…"
        case .start: "Starting…"
        case .edit: "Applying changes…"
        case .restart: "Restarting…"
        case .stop: "Stopping…"
        case .delete: "Deleting…"
        case .pull: "Pulling…"
        case .prune: "Cleaning up…"
        }
    }
}

/// The Linux image download measured from Colima's cache: "120 of about 330 MB" (Colima 0.10.3's image is 332,354,401 bytes).
public enum DownloadAmount {
    public static let expectedBytes: Int64 = 332_354_401

    /// Whole megabytes (10^6), as the words say "MB".
    public static func megabytes(_ bytes: Int64) -> Int { Int((Double(max(0, bytes)) / 1_000_000).rounded(.down)) }

    /// "120 of about 330 MB"
    public static func text(_ bytes: Int64) -> String {
        "\(megabytes(bytes)) of about \(Int((Double(expectedBytes) / 10_000_000).rounded()) * 10) MB"
    }

    /// The step view's running sentence: "Downloading the Linux image · 120 of about 330 MB".
    public static func sentence(_ bytes: Int64) -> String { "Downloading the Linux image · \(text(bytes))" }

    /// The row's short words: "Downloading 120 MB".
    public static func short(_ bytes: Int64) -> String { "Downloading \(megabytes(bytes)) MB" }

    /// 0...0.99 of the expected size (the bar never reads full before Colima moves on).
    public static func fraction(_ bytes: Int64) -> Double { min(0.99, max(0, Double(bytes) / Double(expectedBytes))) }
}

/// Times as the app shows them: "0:07", "1:12", "1:02:05".
public enum ElapsedText {
    public static func format(_ seconds: TimeInterval) -> String {
        let total = max(0, Int(seconds.rounded(.down)))
        let h = total / 3600, m = (total % 3600) / 60, s = total % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%d:%02d", m, s)
    }
}
