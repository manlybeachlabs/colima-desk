@testable import DeskEngine
import DeskKit
import Foundation
import Testing

/// m3-rev-4-01: a run that is not the person's real use never touches the real settings domain or the system's login items.
@Suite struct PrivateRunTests {
    /// Reads (never writes) the stored settings of the real domain.
    private static func realSettings() -> Data? { UserDefaults(suiteName: SettingsStore.suiteName)?.data(forKey: SettingsStore.key) }

    @Test func CASE_SYSTEM_01_privateRunsAreRecognised() {
        #expect(PrivateRun.isPrivate(["DESK_NO_DEFAULT_COLIMA": "1"]))
        #expect(PrivateRun.isPrivate(["COLIMA_HOME": "/tmp/dk-x/colima"]))
        #expect(PrivateRun.isPrivate(["HOME": "/tmp/dk-abc"]))
        #expect(PrivateRun.isPrivate(["DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-x"]))
        #expect(!PrivateRun.isPrivate(["HOME": "/Users/someone", "COLIMA_HOME": "/Users/someone/.colima"]))
    }

    @Test func CASE_SYSTEM_02_privateRunNeverUsesTheRealSuiteOrSystemLoginItem() async {
        for variables in [["DESK_NO_DEFAULT_COLIMA": "1"], ["COLIMA_HOME": "/tmp/dk-x/c"], ["DESK_SETTINGS_SUITE": SettingsStore.suiteName]] {
            #expect(PrivateRun.settingsSuite(variables) != SettingsStore.suiteName)
            #expect(PrivateRun.loginItem(variables, home: "/tmp/dk-x") is RecordingLoginItem)
        }
        #expect(PrivateRun.settingsSuite(["HOME": "/Users/someone"]) == SettingsStore.suiteName)
        #expect(PrivateRun.loginItem(["HOME": "/Users/someone"], home: "/Users/someone") is SMAppServiceLoginItem)
        #expect(PrivateRun.settingsSuite(["DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-q"]) == "cx.castle.colima-desk.test-q")
    }

    @Test func CASE_SYSTEM_03_saveSettingsOnAPrivateRunLeavesTheRealDomainAndLoginItemAlone() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let before = Self.realSettings()
        let variables = ["HOME": home.root, "DESK_NO_DEFAULT_COLIMA": "1", "DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-" + UUID().uuidString]
        defer { SettingsStore.erase(suiteName: PrivateRun.settingsSuite(variables)) }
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
}
