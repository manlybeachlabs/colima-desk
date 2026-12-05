import Foundation

/// A long-running backend operation (start, stop, create, delete, pull) with progress.
/// Named DeskOperation, not Operation, so it never clashes with Foundation.Operation.
public struct DeskOperation: Identifiable, Equatable, Hashable, Codable, Sendable {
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

    public init(id: UUID = UUID(), kind: Kind, machine: String, subject: String? = nil, progress: [String] = [], fraction: Double? = nil, state: State = .queued,
                error: DeskError? = nil, started: Date = Date()) {
        self.id = id
        self.kind = kind
        self.machine = machine
        self.subject = subject
        self.progress = progress
        self.fraction = fraction
        self.state = state
        self.error = error
        self.started = started
    }
}

/// The app's settings (Settings page; stored by SettingsClient).
public struct DeskSettings: Equatable, Hashable, Codable, Sendable {
    public enum Appearance: String, Codable, Sendable, CaseIterable { case system, light, dark }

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

    public init(colimaPath: String? = nil, launchAtLogin: Bool = false, showMenuBarIcon: Bool = true, showInDock: Bool = true, appearance: Appearance = .system,
                defaultMachine: String? = nil, refreshSeconds: Double = 5, confirmDeletes: Bool = true, terminalFontSize: Double = 12, firstRunDone: Bool = false) {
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
    }
}
