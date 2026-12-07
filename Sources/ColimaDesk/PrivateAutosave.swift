import AppKit
import Foundation

/// A private run (fake backend, test, smoke) writes nothing to the app's real preferences domain: SwiftUI autosaves every window's frame
/// (`NSWindow Frame main`, `NSWindow Frame settings`) and AppKit the menu bar item's visibility (`NSStatusItem VisibleCC Item-0`, written
/// when Settings turns the menu bar icon off) there, and cfprefsd keeps the file even after `defaults delete` or the last key's removal.
/// So a private run clears each window's autosave name as soon as AppKit shows it, and drops every write of AppKit's own state (a key
/// starting with `NS`) to the standard domain before it reaches cfprefsd (ps-prefs: the test id's plist on three Macs).
/// The app's own small UI memory never goes there either: every store gets `RootClients.appStorage` (a private run's own suite).
enum PrivateAutosave {
    /// An autosave name that a private run must not keep (any non-empty one).
    static func mustDrop(_ name: String) -> Bool { !name.isEmpty }

    /// Keys of the app's own domain that a window frame or status item autosave writes.
    static func isAutosaveKey(_ key: String) -> Bool {
        key.hasPrefix("NSWindow Frame ") || key.hasPrefix("NSStatusItem ")
    }

    /// A write to the standard domain that a private run drops: the state AppKit and Foundation keep for the app (window frames, the status
    /// item's visibility, split views, panels), all under `NS…` keys. The app's own keys never start with `NS`.
    static func dropsWrite(_ key: String) -> Bool { key.hasPrefix("NS") }

    @MainActor private static var observers: [NSObjectProtocol] = []

    /// Clears the autosave name of every window as it is shown, moved or updated, and drops AppKit's writes to the standard domain.
    @MainActor static func install() {
        _ = defaultsFilter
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

    // MARK: - The standard domain's setters

    /// Installed once per process: each setter of `UserDefaults` skips a `dropsWrite` key on the standard domain and calls the original
    /// for everything else (every other suite, every app key). AppKit writes its state through these setters (`setBool:forKey:` for the
    /// status item, `setObject:forKey:` for a frame), so no file is created or changed.
    private static let defaultsFilter: Void = {
        let standard = UserDefaults.standard
        let drops: (UserDefaults, NSString?) -> Bool = { defaults, key in defaults === standard && dropsWrite((key as String?) ?? "") }
        func replace(_ name: String, _ make: (IMP, Selector) -> Any) {
            let selector = NSSelectorFromString(name)
            guard let method = class_getInstanceMethod(UserDefaults.self, selector) else { return }
            method_setImplementation(method, imp_implementationWithBlock(make(method_getImplementation(method), selector)))
        }
        replace("setObject:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, AnyObject?, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: AnyObject?, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, AnyObject?, NSString?) -> Void
        }
        replace("setURL:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, NSURL?, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: NSURL?, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, NSURL?, NSString?) -> Void
        }
        replace("setBool:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, Bool, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: Bool, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, Bool, NSString?) -> Void
        }
        replace("setInteger:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, Int, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: Int, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, Int, NSString?) -> Void
        }
        replace("setDouble:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, Double, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: Double, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, Double, NSString?) -> Void
        }
        replace("setFloat:forKey:") { imp, sel in
            let original = unsafeBitCast(imp, to: (@convention(c) (UserDefaults, Selector, Float, NSString?) -> Void).self)
            return { (defaults: UserDefaults, value: Float, key: NSString?) in
                if !drops(defaults, key) { original(defaults, sel, value, key) }
            } as @convention(block) (UserDefaults, Float, NSString?) -> Void
        }
    }()
}
