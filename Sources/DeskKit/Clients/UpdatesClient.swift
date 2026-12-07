import Dependencies
import DependenciesMacros
import Foundation

/// What the updater says about this copy of the app: Settings > General's Updates rows read it.
public struct UpdatesStatus: Equatable, Sendable {
    /// This copy updates itself (a feed, a real key, and not a test copy pointed at the public feed).
    public var canUpdate: Bool
    /// "Check for updates automatically" (Sparkle's own setting, kept in the app's preferences).
    public var automaticChecks: Bool
    /// "Download updates automatically" (Sparkle's own setting).
    public var automaticDownloads: Bool
    /// When the last check ran (nil: never).
    public var lastCheck: Date?
    /// Why this copy does not update itself (nil when it does).
    public var reason: String?

    public init(canUpdate: Bool, automaticChecks: Bool, automaticDownloads: Bool, lastCheck: Date? = nil, reason: String? = nil) {
        self.canUpdate = canUpdate
        self.automaticChecks = automaticChecks
        self.automaticDownloads = automaticDownloads
        self.lastCheck = lastCheck
        self.reason = reason
    }

    /// A copy with no updater (tests, previews, `swift run`).
    public static let unavailable = UpdatesStatus(canUpdate: false, automaticChecks: false, automaticDownloads: false,
                                                  reason: UpdatesWords.cannotUpdate)
}

/// The words of updates, in one place (the app menu, the menu bar, Settings).
public enum UpdatesWords {
    public static let checkForUpdates = "Check for Updates…"
    public static let cannotUpdate = "This copy of Colima Desk does not update itself."
    public static let automaticChecks = "Check for updates automatically"
    public static let automaticChecksHelp = "Once a day"
    public static let automaticDownloads = "Download updates automatically"
    public static let automaticDownloadsHelp = "Installed when Colima Desk quits"
    public static let never = "Never"

    /// "Version 0.2.1 (642) · Last checked today at 09:12" style line for Settings.
    public static func lastChecked(_ date: Date?, now: Date = Date(), calendar: Calendar = .current, locale: Locale = .current) -> String {
        guard let date else { return never }
        let time = date.formatted(Date.FormatStyle(date: .omitted, time: .shortened).locale(locale))
        if calendar.isDate(date, inSameDayAs: now) { return "Today at \(time)" }
        if let yesterday = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(date, inSameDayAs: yesterday) {
            return "Yesterday at \(time)"
        }
        return date.formatted(Date.FormatStyle(date: .abbreviated, time: .shortened).locale(locale))
    }
}

/// The app's updater (Sparkle 2 in the app target). `liveValue` is set by the app root (`AppUpdater.client`); the default is a copy
/// that cannot update, so tests, previews and the menu bar's Check for Updates… in a test never reach the network.
@DependencyClient
public struct UpdatesClient: Sendable {
    public var status: @Sendable () async -> UpdatesStatus = { .unavailable }
    /// Check for Updates…: Sparkle's own window says "up to date", shows the update and its notes, or the error.
    /// A copy that cannot update says so in an alert.
    public var checkForUpdates: @Sendable () async -> Void
    public var setAutomaticChecks: @Sendable (_ on: Bool) async -> Void
    public var setAutomaticDownloads: @Sendable (_ on: Bool) async -> Void
}

extension UpdatesClient: TestDependencyKey {
    public static let testValue = UpdatesClient()
    public static let previewValue = UpdatesClient(status: { .unavailable }, checkForUpdates: {}, setAutomaticChecks: { _ in }, setAutomaticDownloads: { _ in })
}

extension DependencyValues {
    public var updatesClient: UpdatesClient {
        get { self[UpdatesClient.self] }
        set { self[UpdatesClient.self] = newValue }
    }
}
