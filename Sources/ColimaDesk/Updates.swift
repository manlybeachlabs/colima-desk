import AppKit
import DeskKit
import Sparkle

// MARK: - Updates (Sparkle 2, T10)
// Colima Desk looks for a newer version once a day (on by default; Settings > General > Updates switches it off) and downloads it
// in the background when "Download updates automatically" is on; Check for Updates… (the app menu, the menu bar, Settings) asks at
// once. Sparkle checks the EdDSA signature of the feed and of the disk image before it opens either. The only requests are the
// feed (appcast.xml) and the disk image; no system profile is sent.
//
// The facts live in Info.plist, written by Scripts/build-app.sh:
//   SUFeedURL (UpdateFeed.releaseURL below, the one place the address is written), SUPublicEDKey (Resources/sparkle-public-key.txt),
//   SUEnableAutomaticChecks, SUScheduledCheckInterval (one day), SUAutomaticallyUpdate, SUEnableSystemProfiling (off),
//   SURequireSignedFeed and SUVerifyUpdateBeforeExtraction (on).
// A copy that cannot update never starts Sparkle (no request, nothing written to its preferences): `swift run` and the tests (no
// app bundle), a build with the placeholder key, and every test copy (not the release id) unless its feed is a local test feed
// (DESK_UPDATE_FEED=http://127.0.0.1:<port>/appcast.xml at build time). Check for Updates… then says this copy does not update itself.

enum UpdateFeed {
    /// Where every Colima Desk looks for a newer version. Moving the feed means changing this one line (Scripts/build-app.sh reads it).
    static let releaseURL = "https://colima-desk.github.io/updates/appcast.xml"
    /// The key a build carries until the real public key is written into Resources/sparkle-public-key.txt: 32 zero bytes, which no
    /// signature can ever match.
    static let placeholderKey = String(repeating: "A", count: 43) + "="
}

/// What Info.plist and the bundle say about updates (pure, for the tests).
struct UpdateSettings: Equatable {
    var feed: URL?
    var publicKey: String
    var bundleIdentifier: String?
    var isAppBundle: Bool

    init(info: [String: Any], bundleIdentifier: String?, isAppBundle: Bool) {
        feed = (info["SUFeedURL"] as? String).flatMap { $0.isEmpty ? nil : URL(string: $0) }
        publicKey = ((info["SUPublicEDKey"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        self.bundleIdentifier = bundleIdentifier
        self.isAppBundle = isAppBundle
    }

    /// A feed on this Mac (the update test's own server).
    var feedIsLocal: Bool {
        guard let feed, feed.scheme == "http" else { return false }
        return feed.host == "127.0.0.1" || feed.host == "localhost"
    }

    /// Why this copy does not update itself; nil when it does.
    var reason: String? {
        guard isAppBundle, bundleIdentifier != nil else { return UpdatesWords.cannotUpdate }
        guard feed != nil, !publicKey.isEmpty, publicKey != UpdateFeed.placeholderKey else { return "This build has no update key, so it does not update itself." }
        // A test copy never reaches the public feed (no network from smoke runs); a local test feed is fine.
        if bundleIdentifier != LaunchOptions.releaseBundleIdentifier && !feedIsLocal { return "This test copy does not update itself." }
        return nil
    }

    var canRun: Bool { reason == nil }

    /// The user agent of the update check: the app's name and version, nothing else.
    static func userAgent(version: String) -> String { "ColimaDesk/\(version)" }
}

@MainActor
final class AppUpdater: NSObject, SPUUpdaterDelegate, SPUStandardUserDriverDelegate {
    static let shared = AppUpdater()

    private(set) var controller: SPUStandardUpdaterController?
    let settings = UpdateSettings(info: Bundle.main.infoDictionary ?? [:], bundleIdentifier: Bundle.main.bundleIdentifier,
                                  isAppBundle: Bundle.main.bundleURL.pathExtension == "app")

    /// Starts Sparkle once (its first scheduled check is its own timer). A copy that cannot update starts nothing.
    func start() {
        guard controller == nil, settings.canRun else { return }
        let c = SPUStandardUpdaterController(startingUpdater: false, updaterDelegate: self, userDriverDelegate: self)
        let version = (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String) ?? "0"
        c.updater.userAgentString = UpdateSettings.userAgent(version: version)
        c.updater.sendsSystemProfile = false
        controller = c
        c.startUpdater()
    }

    var status: UpdatesStatus {
        guard let updater = controller?.updater else {
            return UpdatesStatus(canUpdate: false, automaticChecks: false, automaticDownloads: false, reason: settings.reason ?? UpdatesWords.cannotUpdate)
        }
        return UpdatesStatus(canUpdate: true, automaticChecks: updater.automaticallyChecksForUpdates,
                             automaticDownloads: updater.automaticallyDownloadsUpdates, lastCheck: updater.lastUpdateCheckDate)
    }

    /// Check for Updates…: Sparkle's own window says "up to date", shows the update and its notes, or the error.
    func checkForUpdates() {
        NSApplication.shared.activate()
        guard let c = controller else {
            let alert = NSAlert()
            alert.messageText = "Updates are off"
            alert.informativeText = settings.reason ?? UpdatesWords.cannotUpdate
            alert.addButton(withTitle: "OK")
            alert.runModal()
            return
        }
        c.checkForUpdates(nil)
    }

    func setAutomaticChecks(_ on: Bool) { controller?.updater.automaticallyChecksForUpdates = on }
    func setAutomaticDownloads(_ on: Bool) { controller?.updater.automaticallyDownloadsUpdates = on }

    /// The client the features use (Settings, the app menu, the menu bar).
    nonisolated static var client: UpdatesClient {
        UpdatesClient(
            status: { await MainActor.run { AppUpdater.shared.status } },
            checkForUpdates: { await MainActor.run { AppUpdater.shared.checkForUpdates() } },
            setAutomaticChecks: { on in await MainActor.run { AppUpdater.shared.setAutomaticChecks(on) } },
            setAutomaticDownloads: { on in await MainActor.run { AppUpdater.shared.setAutomaticDownloads(on) } }
        )
    }

    // MARK: SPUStandardUserDriverDelegate
    /// Colima Desk often lives in the menu bar with no window: a newer version found by the daily check would open its window behind
    /// other apps, so the app brings it to the front itself.
    nonisolated var supportsGentleScheduledUpdateReminders: Bool { true }
    nonisolated func standardUserDriverShouldHandleShowingScheduledUpdate(_ update: SUAppcastItem, andInImmediateFocus immediateFocus: Bool) -> Bool { true }
    nonisolated func standardUserDriverWillHandleShowingUpdate(_ handleShowingUpdate: Bool, forUpdate update: SUAppcastItem, state: SPUUserUpdateState) {
        guard handleShowingUpdate, !state.userInitiated else { return }
        MainActor.assumeIsolated { NSApplication.shared.activate() }
    }
}
