import AppKit
import Foundation
import Testing
@testable import ColimaDesk

/// m3-rev-4-01: dev, test and smoke runs do not save window restoration to the person's account.
@Suite struct AppPrivateRunTests {
    @Test func CASE_ROOT_20_privateRunsKeepWindowsOffTheAccount() {
        var fake = LaunchOptions(); fake.backend = .fake
        var live = LaunchOptions(); live.backend = .live
        #expect(RootClients.windowRestorationOff(fake, environment: [:]))
        #expect(RootClients.windowRestorationOff(live, environment: ["DESK_NO_DEFAULT_COLIMA": "1"]))
        #expect(RootClients.windowRestorationOff(live, environment: ["COLIMA_HOME": "/tmp/dk-x/colima"]))
        #expect(!RootClients.windowRestorationOff(live, environment: ["HOME": "/Users/<name>"]))
    }
}

/// L-42: a private run's windows keep no autosave name, so the app's real domain gets no `NSWindow Frame …` or `NSStatusItem …` key.
@Suite @MainActor struct AppPrivateAutosaveTests {
    @Test func CASE_ROOT_32_privateRunDropsWindowAndStatusItemAutosave() {
        #expect(PrivateAutosave.mustDrop("main-AppWindow-1"))
        #expect(!PrivateAutosave.mustDrop(""))
        #expect(PrivateAutosave.isAutosaveKey("NSWindow Frame main"))
        #expect(PrivateAutosave.isAutosaveKey("NSStatusItem VisibleCC Item-0"))
        #expect(!PrivateAutosave.isAutosaveKey("NSQuitAlwaysKeepsWindows"))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.titled], backing: .buffered, defer: true)
        window.setFrameAutosaveName("private-autosave-proof")
        PrivateAutosave.install()
        NotificationCenter.default.post(name: NSWindow.didUpdateNotification, object: window)
        #expect(window.frameAutosaveName.isEmpty)
    }
}

/// The build handed to a person starts on the person's own Colima; every test or dev build starts on the fake world unless told.
@Suite struct LaunchDefaultBackendTests {
    @Test func CASE_ROOT_33_releaseBuildDefaultsToLiveEveryOtherBuildToFake() {
        #expect(LaunchOptions.parse([], bundleIdentifier: "cx.castle.colima-desk.app").backend == .live)
        #expect(LaunchOptions.parse([], bundleIdentifier: "cx.castle.colima-desk.test").backend == .fake)
        #expect(LaunchOptions.parse([], bundleIdentifier: nil).backend == .fake)
        // macOS adds its own arguments when Finder opens the app: they change nothing.
        #expect(LaunchOptions.parse(["-NSDocumentRevisionsDebugMode", "YES"], bundleIdentifier: "cx.castle.colima-desk.app").backend == .live)
        // An explicit --backend wins over the default in both builds.
        #expect(LaunchOptions.parse(["--backend", "fake"], bundleIdentifier: "cx.castle.colima-desk.app").backend == .fake)
        #expect(LaunchOptions.parse(["--backend", "live"], bundleIdentifier: "cx.castle.colima-desk.test").backend == .live)
        // The release build on live follows the saved first-run state (shows it until done).
        #expect(LaunchOptions.parse([], bundleIdentifier: "cx.castle.colima-desk.app").firstRunMode == .auto)
    }
}
