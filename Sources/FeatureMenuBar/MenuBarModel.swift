import DeskKit
import Foundation

/// The four states of the status icon.
public enum IconState: String, Equatable, Sendable, CaseIterable {
    case running, changing, stopped, error

    /// VoiceOver text and tooltip (from colima-desktop's `StatusIconRenderer`, MIT).
    public var accessibilityText: String {
        switch self {
        case .running: "Colima running"
        case .changing: "Colima changing state"
        case .stopped: "Colima stopped"
        case .error: "Colima error"
        }
    }
}

/// One item of the Context submenu: a running machine (or "Another Docker app"), the current one checked.
public struct ContextItem: Equatable, Identifiable, Sendable {
    public var id: String
    public var title: String
    public var checked: Bool
    /// The machine to switch to; nil for "Another Docker app" (shown, not chosen here).
    public var machine: String?
}

/// "work · Creating… 1:12".
public func creatingTitle(_ create: DeskOperation, now: Date) -> String {
    "\(shortened(create.machine)) · Creating… \(ElapsedText.format(now.timeIntervalSince(create.started)))"
}

/// The word a machine row shows for its state.
public func stateWord(_ status: MachineStatus) -> String {
    switch status {
    case .running: "Running"
    case .stopped: "Stopped"
    case .starting: "Starting…"
    case .stopping: "Stopping…"
    case .error: "Error"
    }
}

/// Which item a machine row offers.
public enum RowItem: Equatable, Sendable {
    case start, stop, none

    public static func of(_ status: MachineStatus) -> RowItem {
        switch status {
        case .running: .stop
        case .stopped, .error: .start
        case .starting, .stopping: .none
        }
    }

    public var title: String? {
        switch self {
        case .start: "Start"
        case .stop: "Stop"
        case .none: nil
        }
    }
}

/// The Dock icon shows only while a window is open (the activation policy the app root applies).
public enum DockPolicy: Equatable, Sendable {
    case regular, accessory

    public static func forWindowCount(_ count: Int) -> DockPolicy { count > 0 ? .regular : .accessory }
}
