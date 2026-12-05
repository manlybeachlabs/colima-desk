import AppKit
import Foundation

/// A private run (fake backend, test, smoke) writes nothing to the app's real preferences domain: SwiftUI autosaves every window's frame
/// (`NSWindow Frame main`, `NSWindow Frame settings`) and the menu bar item's visibility (`NSStatusItem VisibleCC Item-0`) there, and
/// cfprefsd keeps the file even after `defaults delete`. So a private run clears each window's autosave name as soon as AppKit shows it,
/// before a frame change is saved.
enum PrivateAutosave {
    /// An autosave name that a private run must not keep (any non-empty one).
    static func mustDrop(_ name: String) -> Bool { !name.isEmpty }

    /// Keys of the app's own domain that a window frame or status item autosave writes.
    static func isAutosaveKey(_ key: String) -> Bool {
        key.hasPrefix("NSWindow Frame ") || key.hasPrefix("NSStatusItem ")
    }

    @MainActor private static var observers: [NSObjectProtocol] = []

    /// Clears the autosave name of every window as it is shown, moved or updated.
    @MainActor static func install() {
        guard observers.isEmpty else { return }
        let names: [Notification.Name] = [NSWindow.didUpdateNotification, NSWindow.didBecomeKeyNotification, NSWindow.didBecomeMainNotification,
                                          NSWindow.willMoveNotification, NSWindow.didExposeNotification]
        for name in names {
            observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { note in
                guard let window = note.object as? NSWindow, mustDrop(window.frameAutosaveName) else { return }
                window.setFrameAutosaveName("")
            })
        }
    }
}
