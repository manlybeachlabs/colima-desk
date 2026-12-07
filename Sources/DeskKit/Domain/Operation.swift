import Foundation

/// A long-running backend operation (start, stop, create, delete, pull) with progress.
/// Named DeskOperation, not Operation, so it never clashes with Foundation.Operation.
public struct DeskOperation: Identifiable, Equatable, Hashable, Codable, Sendable {
    /// What an edit is for, when the app knows more than "applying changes".
    public enum Purpose: String, Codable, Sendable, CaseIterable {
        case kubernetesOn, kubernetesOff
    }

    public enum Kind: String, Codable, Sendable, CaseIterable {
        case start, stop, restart, create, edit, delete, pull, prune
    }

    public enum State: String, Codable, Sendable, CaseIterable {
        case queued, running, succeeded, failed, cancelled

        public var isFinished: Bool { self == .succeeded || self == .failed || self == .cancelled }
    }

    public var id: UUID
    public var kind: Kind
    /// Machine name the operation runs on.
    public var machine: String
    /// What it works on besides the machine, e.g. the image reference of a pull.
    public var subject: String?
    /// Progress lines as the command prints them (Colima's `INFO[...]` lines, pull status).
    public var progress: [String]
    /// 0...1 when known.
    public var fraction: Double?
    public var state: State
    public var error: DeskError?
    public var started: Date
    /// The steps of a machine create or start (download, machine, Docker, …) as the progress lines show them; empty until the queue fills them,
    /// and for operations without steps (pull, prune). See `OperationProgress`.
    public var steps: [OperationStep]
    /// Bytes of the Linux image downloaded so far, measured from the file growing in Colima's cache (Colima prints no amount without a
    /// terminal); nil when no file grows (the bar falls back to a stripe).
    public var downloadedBytes: Int64?
    /// Why an edit restarts the machine, when it turns Kubernetes on or off: the pages under it say so in one calm line (T3).
    public var purpose: Purpose?
    /// The image file stopped growing at about its size while Colima unpacks and checks it (it prints nothing then): "Unpacking the Linux image…".
    public var unpacking: Bool = false

    public init(id: UUID = UUID(), kind: Kind, machine: String, subject: String? = nil, progress: [String] = [], fraction: Double? = nil, state: State = .queued,
                error: DeskError? = nil, started: Date = Date(), steps: [OperationStep] = [], downloadedBytes: Int64? = nil) {
        self.id = id
        self.kind = kind
        self.machine = machine
        self.subject = subject
        self.progress = progress
        self.fraction = fraction
        self.state = state
        self.error = error
        self.started = started
        self.steps = steps
        self.downloadedBytes = downloadedBytes
    }

    private enum CodingKeys: String, CodingKey { case id, kind, machine, subject, progress, fraction, state, error, started, steps, downloadedBytes, unpacking, purpose }

    /// Older saved operations have no `steps`: they decode with none.
    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(UUID.self, forKey: .id)
        kind = try c.decode(Kind.self, forKey: .kind)
        machine = try c.decode(String.self, forKey: .machine)
        subject = try c.decodeIfPresent(String.self, forKey: .subject)
        progress = try c.decodeIfPresent([String].self, forKey: .progress) ?? []
        fraction = try c.decodeIfPresent(Double.self, forKey: .fraction)
        state = try c.decode(State.self, forKey: .state)
        error = try c.decodeIfPresent(DeskError.self, forKey: .error)
        started = try c.decode(Date.self, forKey: .started)
        steps = try c.decodeIfPresent([OperationStep].self, forKey: .steps) ?? []
        downloadedBytes = try c.decodeIfPresent(Int64.self, forKey: .downloadedBytes)
        unpacking = try c.decodeIfPresent(Bool.self, forKey: .unpacking) ?? false
        purpose = try c.decodeIfPresent(Purpose.self, forKey: .purpose)
    }

    /// Colima printed `done`: every step is done, though the command may still be closing (the page flips to Running here, not seconds later).
    public var stepsDone: Bool { !steps.isEmpty && steps.allSatisfy { $0.status == .done } }
}

/// The app's settings (Settings page; stored by SettingsClient).
public struct DeskSettings: Equatable, Hashable, Codable, Sendable {
    public enum Appearance: String, Codable, Sendable, CaseIterable { case system, light, dark }
    /// What Quit does when machines run (menubar-S36, settings-S25): ask (the default), stop them first, or leave them running.
    public enum QuitMachines: String, Codable, Sendable, CaseIterable { case ask, stop, keepRunning }

    /// A colima executable the person chose; nil to find it on PATH and in Homebrew's folders.
    public var colimaPath: String?
    public var launchAtLogin: Bool
    public var showMenuBarIcon: Bool
    public var showInDock: Bool
    public var appearance: Appearance
    /// The machine the app opens on; nil for the first running one.
    public var defaultMachine: String?
    /// Seconds between polls of machine state.
    public var refreshSeconds: Double
    public var confirmDeletes: Bool
    public var terminalFontSize: Double
    /// The first-run screen was finished.
    public var firstRunDone: Bool
    /// Start the default machine when Colima Desk opens, as Docker Desktop and OrbStack start their engine (on unless turned off).
    public var startDefaultMachineOnOpen: Bool
    /// What Quit does when machines run; saved by the quit question's "Don't ask again" or chosen in General.
    public var quitWithMachinesRunning: QuitMachines

    public init(colimaPath: String? = nil, launchAtLogin: Bool = false, showMenuBarIcon: Bool = true, showInDock: Bool = true, appearance: Appearance = .system,
                defaultMachine: String? = nil, refreshSeconds: Double = 5, confirmDeletes: Bool = true, terminalFontSize: Double = 12, firstRunDone: Bool = false,
                startDefaultMachineOnOpen: Bool = true, quitWithMachinesRunning: QuitMachines = .ask) {
        self.colimaPath = colimaPath
        self.launchAtLogin = launchAtLogin
        self.showMenuBarIcon = showMenuBarIcon
        self.showInDock = showInDock
        self.appearance = appearance
        self.defaultMachine = defaultMachine
        self.refreshSeconds = refreshSeconds
        self.confirmDeletes = confirmDeletes
        self.terminalFontSize = terminalFontSize
        self.firstRunDone = firstRunDone
        self.startDefaultMachineOnOpen = startDefaultMachineOnOpen
        self.quitWithMachinesRunning = quitWithMachinesRunning
    }

    private enum CodingKeys: String, CodingKey {
        case colimaPath, launchAtLogin, showMenuBarIcon, showInDock, appearance, defaultMachine, refreshSeconds, confirmDeletes, terminalFontSize, firstRunDone
        case startDefaultMachineOnOpen, quitWithMachinesRunning
    }

    /// A settings file from an older version lacks the newer fields: each missing one takes its default.
    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = DeskSettings()
        colimaPath = try c.decodeIfPresent(String.self, forKey: .colimaPath)
        launchAtLogin = try c.decodeIfPresent(Bool.self, forKey: .launchAtLogin) ?? d.launchAtLogin
        showMenuBarIcon = try c.decodeIfPresent(Bool.self, forKey: .showMenuBarIcon) ?? d.showMenuBarIcon
        showInDock = try c.decodeIfPresent(Bool.self, forKey: .showInDock) ?? d.showInDock
        appearance = try c.decodeIfPresent(Appearance.self, forKey: .appearance) ?? d.appearance
        defaultMachine = try c.decodeIfPresent(String.self, forKey: .defaultMachine)
        refreshSeconds = try c.decodeIfPresent(Double.self, forKey: .refreshSeconds) ?? d.refreshSeconds
        confirmDeletes = try c.decodeIfPresent(Bool.self, forKey: .confirmDeletes) ?? d.confirmDeletes
        terminalFontSize = try c.decodeIfPresent(Double.self, forKey: .terminalFontSize) ?? d.terminalFontSize
        firstRunDone = try c.decodeIfPresent(Bool.self, forKey: .firstRunDone) ?? d.firstRunDone
        startDefaultMachineOnOpen = try c.decodeIfPresent(Bool.self, forKey: .startDefaultMachineOnOpen) ?? d.startDefaultMachineOnOpen
        // An unknown value (from a newer version) asks, the safe default.
        quitWithMachinesRunning = (try? c.decodeIfPresent(QuitMachines.self, forKey: .quitWithMachinesRunning)) ?? d.quitWithMachinesRunning
    }
}
