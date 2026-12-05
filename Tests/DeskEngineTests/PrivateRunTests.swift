@testable import DeskEngine
import DeskKit
import Foundation
import Testing

/// m3-rev-4-01: a run that is not the person's real use never touches the real settings domain or the system's login items.
@Suite struct PrivateRunTests {
    /// Reads the stored settings of the real domain.
    private static func realSettings() -> Data? { UserDefaults(suiteName: SettingsStore.suiteName)?.data(forKey: SettingsStore.key) }

    /// Puts the real domain's settings back as they were before the test, only when a regression changed them: a passing run never writes it.
    private static func restoreRealSettings(_ before: Data?) {
        guard realSettings() != before, let real = UserDefaults(suiteName: SettingsStore.suiteName) else { return }
        if let before { real.set(before, forKey: SettingsStore.key) } else { real.removeObject(forKey: SettingsStore.key) }
    }

    @Test func CASE_SYSTEM_01_privateRunsAreRecognised() {
        #expect(PrivateRun.isPrivate(["DESK_NO_DEFAULT_COLIMA": "1"]))
        #expect(PrivateRun.isPrivate(["COLIMA_HOME": "/tmp/dk-x/colima"]))
        #expect(PrivateRun.isPrivate(["HOME": "/tmp/dk-abc"]))
        #expect(PrivateRun.isPrivate(["DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-x"]))
        #expect(!PrivateRun.isPrivate(["HOME": "/Users/<name>", "COLIMA_HOME": "/Users/<name>/.colima"]))
    }

    @Test func CASE_SYSTEM_02_privateRunNeverUsesTheRealSuiteOrSystemLoginItem() async {
        for variables in [["DESK_NO_DEFAULT_COLIMA": "1"], ["COLIMA_HOME": "/tmp/dk-x/c"], ["DESK_SETTINGS_SUITE": SettingsStore.suiteName]] {
            #expect(PrivateRun.settingsSuite(variables) != SettingsStore.suiteName)
            #expect(PrivateRun.loginItem(variables, home: "/tmp/dk-x") is RecordingLoginItem)
        }
        #expect(PrivateRun.settingsSuite(["HOME": "/Users/<name>"]) == SettingsStore.suiteName)
        #expect(PrivateRun.loginItem(["HOME": "/Users/<name>"], home: "/Users/<name>") is SMAppServiceLoginItem)
        #expect(PrivateRun.settingsSuite(["DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-q"]) == "cx.castle.colima-desk.test-q")
    }

    @Test func CASE_SYSTEM_03_saveSettingsOnAPrivateRunLeavesTheRealDomainAndLoginItemAlone() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let before = Self.realSettings()
        defer { Self.restoreRealSettings(before) }
        let variables = ["HOME": home.root, "DESK_NO_DEFAULT_COLIMA": "1", "DESK_SETTINGS_SUITE": TestDefaults.newSuite(in: home.root)]
        defer { TestDefaults.erase(PrivateRun.settingsSuite(variables)) }
        // The default suite and login item of the adapter: what the app builds.
        let adapter = SystemAdapter(environment: HostEnvironment(variables: variables, home: home.root))
        var settings = DeskSettings(); settings.launchAtLogin = true; settings.firstRunDone = true
        try await adapter.saveSettings(settings)
        #expect(try await adapter.loadSettings().launchAtLogin)
        #expect(try await adapter.loadSettings().firstRunDone)
        #expect(Self.realSettings() == before)
        let log = try String(contentsOfFile: home.root + "/.desk-login-item.log", encoding: .utf8)
        #expect(log == "setEnabled(true)\n")
        try await adapter.setLaunchAtLogin(false)
        #expect(try await adapter.launchAtLogin() == false)
    }

    /// Unit tests leaked empty `cx.castle.colima-desk.test-<UUID>.plist` files into ~/Library/Preferences (cfprefsd writes them back after
    /// removePersistentDomain): a test suite lives inside its private /tmp/dk- folder, so saving through it never reaches the account's folder.
    @Test func CASE_SYSTEM_04_aTestSuiteLeavesNoFileBehind() async throws {
        let home = PrivateHome()
        let other = TestDefaults.newSuite()
        for suite in [home.suite, other] {
            #expect(suite.hasPrefix("/tmp/dk-"), "\(suite) is not inside a private folder")
            try await home.adapter(suite: suite).saveSettings(DeskSettings(firstRunDone: true))
            #expect(try await home.adapter(suite: suite).loadSettings().firstRunDone)
            #expect(FileManager.default.fileExists(atPath: suite + ".plist") || UserDefaults(suiteName: suite)?.data(forKey: SettingsStore.key) != nil)
            #expect(!FileManager.default.fileExists(atPath: TestDefaults.accountPlist(suite)), "\(suite) reached ~/Library/Preferences")
        }
        home.remove()
        TestDefaults.erase(other)
        #expect(UserDefaults(suiteName: other)?.data(forKey: SettingsStore.key) == nil)
    }
}
