import DeskEngine
import DeskKit
import Foundation
import Testing

@Suite struct SystemSettingsTests {
    @Test func context_settings_engine_S12_defaults() async throws {
        let home = PrivateHome(); defer { home.remove() }
        #expect(try await home.adapter().loadSettings() == DeskSettings())
    }

    @Test func context_settings_engine_S13_roundTrip() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let suite = TestDefaults.newSuite(in: home.root)
        defer { TestDefaults.erase(suite) }
        let saved = DeskSettings(colimaPath: "/x/colima", showMenuBarIcon: false, appearance: .dark, defaultMachine: "work", refreshSeconds: 10, firstRunDone: true)
        try await home.adapter(suite: suite).saveSettings(saved)
        #expect(try await home.adapter(suite: suite).loadSettings() == saved)
        #expect(try await home.adapter(suite: TestDefaults.newSuite(in: home.root)).loadSettings() == DeskSettings())
        #expect(SettingsStore.suiteName == "cx.castle.colima-desk")
    }

    @Test func context_settings_engine_S14_loginState() async throws {
        let home = PrivateHome(); defer { home.remove() }
        #expect(try await home.adapter(login: FakeLoginItem(.enabled)).launchAtLogin() == true)
        #expect(try await home.adapter(login: FakeLoginItem(.disabled)).launchAtLogin() == false)
        #expect(try await home.adapter(login: FakeLoginItem(.requiresApproval)).launchAtLogin() == false)
        #expect(try await home.adapter(login: FakeLoginItem(.enabled)).loadSettings().launchAtLogin == true)
    }

    @Test func context_settings_engine_S15_loginSwitch() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let login = FakeLoginItem()
        let adapter = home.adapter(login: login)
        try await adapter.setLaunchAtLogin(true)
        try await adapter.setLaunchAtLogin(true)
        #expect(await login.changes == 1)
        try await adapter.setLaunchAtLogin(false)
        #expect(await login.changes == 2)
        let refusing = home.adapter(login: FakeLoginItem(refuse: true))
        do { try await refusing.setLaunchAtLogin(true); Issue.record("should fail") } catch let error as DeskError {
            #expect(error.code == .permissionDenied)
            #expect(error.recovery?.contains("Login Items") == true)
        }
    }
}

@Suite struct SystemHostTests {
    @Test func context_settings_engine_S16_hostResources() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let resources = try await home.adapter().hostResources()
        #expect(resources.cpuCount > 0)
        #expect(resources.memoryBytes > 0)
    }

    @Test func context_settings_engine_S17_colimaPathOrder() async throws {
        let home = PrivateHome(); defer { home.remove() }
        func locator(existing: Set<String>, extra: [String: String] = [:]) -> ColimaPathLocator {
            ColimaPathLocator(environment: HostEnvironment(variables: ["PATH": "/a:/b"].merging(extra) { $1 }, home: home.root), isExecutable: { existing.contains($0) })
        }
        let all: Set<String> = ["/chosen/colima", "/env/colima", "/a/colima", "/b/colima", "/opt/homebrew/bin/colima", "/usr/local/bin/colima"]
        #expect(locator(existing: all, extra: ["COLIMA_PATH": "/env/colima"]).findColima(chosen: "/chosen/colima") == "/env/colima")
        #expect(locator(existing: all).findColima(chosen: "/chosen/colima") == "/chosen/colima")
        #expect(locator(existing: all, extra: ["COLIMA_PATH": "/env/colima"]).findColima(chosen: nil) == "/env/colima")
        #expect(locator(existing: all).findColima(chosen: "/missing/colima") == "/a/colima")
        #expect(locator(existing: ["/b/colima", "/opt/homebrew/bin/colima"]).findColima(chosen: nil) == "/b/colima")
        #expect(locator(existing: ["/usr/local/bin/colima", "/opt/homebrew/bin/colima"]).findColima(chosen: nil) == "/opt/homebrew/bin/colima")
        #expect(locator(existing: []).findColima(chosen: nil) == nil)
        // Pinned (COLIMA_PATH set, even to a missing file, or DESK_NO_DEFAULT_COLIMA=1): Homebrew's folders are never tried.
        #expect(locator(existing: ["/opt/homebrew/bin/colima"], extra: ["COLIMA_PATH": "/missing/colima"]).findColima(chosen: nil) == nil)
        // A missing COLIMA_PATH never falls back to a colima on PATH or the chosen path (a fake run on a Mac with Homebrew's colima).
        #expect(locator(existing: ["/a/colima", "/chosen/colima"], extra: ["COLIMA_PATH": "/missing/colima"]).findColima(chosen: "/chosen/colima") == nil)
        #expect(locator(existing: ["/opt/homebrew/bin/colima"], extra: ["DESK_NO_DEFAULT_COLIMA": "1"]).findColima(chosen: nil) == nil)
        #expect(locator(existing: ["/b/colima", "/opt/homebrew/bin/colima"], extra: ["DESK_NO_DEFAULT_COLIMA": "1"]).findColima(chosen: nil) == "/b/colima")
        // The adapter takes the path of the saved setting first.
        let adapter = SystemAdapter(environment: home.environment, settingsSuite: home.suite, loginItem: FakeLoginItem(), locator: locator(existing: ["/a/colima"]))
        #expect(await adapter.colimaPath() == "/a/colima")
    }

    @Test func context_settings_engine_S18_machineContextNames() {
        #expect(ContextNames.context(forMachine: "default") == "colima")
        #expect(ContextNames.context(forMachine: "work") == "colima-work")
        #expect(ContextNames.machine(forContext: "colima-work") == "work")
        #expect(ContextNames.machine(forContext: "colima") == "default")
        #expect(ContextNames.machine(forContext: "orbstack") == nil)
    }
}
