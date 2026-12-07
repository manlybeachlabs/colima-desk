import Foundation

/// One step of creating or starting a Colima machine, in the order `colima start` prints them.
/// The words are the app's one voice for these steps (machine create sheet, Machines row, first run, menu bar, engine-off pages).
public enum MachineStep: String, Codable, Sendable, CaseIterable {
    /// `kubernetesDownload`: Colima downloads and installs Kubernetes (k3s) into the machine, the first time it is turned on (T3).
    case download, vm, docker, kubernetesDownload, kubernetes, dockerCommands

    /// The step's label in a list of steps.
    public var title: String {
        switch self {
        case .download: "Download Linux image"
        case .kubernetesDownload: "Download Kubernetes"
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
        case .kubernetesDownload: "Downloading Kubernetes (about \(KubernetesDownload.aboutMegabytes) MB)…"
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
        case .kubernetesDownload: "Getting Kubernetes…"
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
        case .kubernetesDownload: "Kubernetes installed"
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
    /// Why an edit restarts the machine (Kubernetes on or off).
    public var purpose: DeskOperation.Purpose?
    /// Bytes downloaded so far of the step that downloads (the Linux image or Kubernetes), measured from Colima's cache.
    public var downloadedBytes: Int64?
    public var unpacking: Bool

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
        purpose = op.purpose
        downloadedBytes = op.downloadedBytes
        unpacking = op.unpacking
        if let purpose = op.purpose, op.kind == .edit { title = Self.purposeTitle(purpose, machine: op.machine) }
    }

    /// "Restarting default to turn on Kubernetes".
    public static func purposeTitle(_ purpose: DeskOperation.Purpose, machine: String) -> String {
        switch purpose {
        case .kubernetesOn: "Restarting \(machine) to turn on Kubernetes"
        case .kubernetesOff: "Restarting \(machine) to turn off Kubernetes"
        }
    }

    /// The page headline while the machine restarts for Kubernetes: "default is restarting to turn on Kubernetes"; nil for other operations.
    public var restartHeadline: String? {
        guard kind == .edit, let purpose else { return nil }
        switch purpose {
        case .kubernetesOn: return "\(machine) is restarting to turn on Kubernetes"
        case .kubernetesOff: return "\(machine) is restarting to turn off Kubernetes"
        }
    }

    /// The sentence under the pages' restarting line: whose download it is while Kubernetes turns on (owner 2.2); nil otherwise.
    public var restartNote: String? {
        guard kind == .edit, purpose == .kubernetesOn else { return nil }
        return KubernetesNotice.whoDownloads
    }

    /// The words of a step at this moment: a machine that already exists restarts ("Restarting the machine…"), a download names its amount
    /// ("Downloading Kubernetes · 42 of about 240 MB"), never a step that names what is not being downloaded.
    public func words(_ step: OperationStep) -> String {
        let restarts = kind == .edit || kind == .restart
        switch step.status {
        case .done:
            return step.step.doneTitle(machine: machine)
        case .running:
            if step.step == .vm, restarts { return "Restarting the machine…" }
            if step.step == .download, unpacking { return "Unpacking the Linux image…" }
            if let bytes = downloadedBytes, step.step == .download { return DownloadAmount.sentence(bytes) }
            if let bytes = downloadedBytes, step.step == .kubernetesDownload { return KubernetesDownload.sentence(bytes) }
            return step.step.runningTitle
        case .waiting, .failed:
            if step.step == .vm, restarts { return "Restart the machine" }
            return step.step.title
        }
    }

    /// The running step's words now, without the time (the engine-off line ticks its own); nil without a running step.
    public var currentWords: String? { current.map(words) }

    /// The running step in one line with the time: "Downloading Kubernetes · 42 of about 240 MB · 0:35"; without a step, the busy word.
    public var stepLine: String {
        let time = ElapsedText.format(elapsed)
        guard let current else { return "\(Self.busyWord(kind)) \(time)" }
        let words = self.words(current)
        return words.hasSuffix("…") ? "\(words) \(time)" : "\(words) · \(time)"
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

/// Kubernetes (k3s) as Colima downloads it the first time it is turned on: the k3s program and its images, into Colima's cache
/// (`$HOME/Library/Caches/colima/caches/<sha256 of the URL>.downloading`, no progress line without a terminal). Sizes of k3s v1.35.0+k3s1
/// for arm64, Colima 0.10's default: k3s-arm64 69,009,592 bytes, k3s-airgap-images-arm64.tar.gz 170,695,526 bytes.
public enum KubernetesDownload {
    public static let expectedBytes: Int64 = 69_009_592 + 170_695_526

    /// "240": the size the notice and the step say.
    public static var aboutMegabytes: Int { Int((Double(expectedBytes) / 10_000_000).rounded()) * 10 }

    /// "42 of about 240 MB"
    public static func text(_ bytes: Int64) -> String { "\(DownloadAmount.megabytes(bytes)) of about \(aboutMegabytes) MB" }

    /// "Downloading Kubernetes · 42 of about 240 MB"
    public static func sentence(_ bytes: Int64) -> String { "Downloading Kubernetes · \(text(bytes))" }

    /// "Downloading 42 MB" (a Machines row).
    public static func short(_ bytes: Int64) -> String { "Downloading \(DownloadAmount.megabytes(bytes)) MB" }

    /// 0...0.99 of the expected size.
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
