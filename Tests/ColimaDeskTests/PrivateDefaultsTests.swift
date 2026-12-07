import AppKit
import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import ColimaDesk

/// ps-prefs: a private run (fake, live over the fakes, test, render, smoke) writes nothing to the app's own preferences domain. Seen on three
/// Macs: the test id's `cx.castle.colima-desk.test.plist` got `containersCollapsed_<machine>`, `logsTextSize`, `logsWrapLines` (an item
/// window's store), `NSStatusItem VisibleCC Item-0` (the menu bar icon turned off in Settings) and `NSWindow Frame main`.
/// Each test runs where the app runs: in the `.live` dependency context the unscoped `defaultAppStorage` is `UserDefaults.standard`,
/// the app's own domain.
@Suite(.serialized) @MainActor struct AppPrivateDefaultsTests {
    static let uiMemoryKeys = ["containersCollapsed_default", "logsTextSize", "logsWrapLines"]

    /// Open in New Window's container store keeps its folds and the Logs tab's wrap and text size in the app's settings store (a private
    /// run's own suite), as the main window's store does; never in the standard domain.
    @Test func CASE_ROOT_48_itemWindowKeepsUIMemoryOffTheStandardDomain() async throws {
        let standard = UserDefaults.standard
        let before = Self.uiMemoryKeys.filter { standard.object(forKey: $0) != nil }
        defer { for key in Self.uiMemoryKeys where !before.contains(key) { standard.removeObject(forKey: key) } }
        try #require(before.isEmpty, "the test process's standard domain already has \(before)")

        let world = World(scenario: .busy20, delay: .zero)
        let ref = ItemWindowRef(kind: .container, id: "unknown", machine: "default", title: "web")
        let item = withDependencies { $0.context = .live } operation: { ItemWindowStore.make(ref, clients: world.clients) }
        guard case let .container(store, _) = item else { Issue.record("not a container window"); return }
        store.send(.onAppear)
        for _ in 0..<200 where !store.hasLoaded { try await Task.sleep(for: .milliseconds(25)) }
        let first = try #require(store.containers.first, "the fake world's list did not load")
        store.send(.selected(.container(first.id)))
        for _ in 0..<200 where store.detail?.logs == nil { try await Task.sleep(for: .milliseconds(25)) }
        #expect(store.detail?.logs != nil)

        let leaked = Self.uiMemoryKeys.filter { standard.object(forKey: $0) != nil }
        #expect(leaked.isEmpty, "an item window wrote \(leaked) to the app's own domain")
        // ...and they are where the main window keeps them: the app's settings store (here the fake run's throwaway suite).
        #expect(RootClients.appStorage !== standard)
        #expect(RootClients.appStorage.object(forKey: "logsTextSize") != nil)
    }

    /// A private run hides the status item and saves a window frame without either reaching the app's own domain: AppKit writes
    /// `NSStatusItem VisibleCC <name>` when an item is hidden (the menu bar icon switch) and `NSWindow Frame <name>` for an autosaved frame.
    @Test func CASE_ROOT_49_privateRunKeepsAppKitStateOffTheStandardDomain() {
        let standard = UserDefaults.standard
        let name = "ps-prefs-proof-\(UUID().uuidString.prefix(8))"
        let written = { standard.dictionaryRepresentation().keys.filter { $0.contains(name) }.sorted() }
        defer { for key in written() { standard.removeObject(forKey: key) } }
        _ = NSApplication.shared
        PrivateAutosave.install()

        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.autosaveName = name
        item.isVisible = false
        #expect(!item.isVisible)   // hidden all the same: AppKit does not read its own write back
        item.isVisible = true
        #expect(item.isVisible)
        NSStatusBar.system.removeStatusItem(item)

        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 200), styleMask: [.titled], backing: .buffered, defer: true)
        window.saveFrame(usingName: name)

        #expect(written().isEmpty, "AppKit saved \(written()) in the app's own domain")
    }
}
