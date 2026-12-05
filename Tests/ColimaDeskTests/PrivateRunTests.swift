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
