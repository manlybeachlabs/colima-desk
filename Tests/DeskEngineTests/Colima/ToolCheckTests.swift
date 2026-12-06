import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// The tools check and Homebrew installer of first run (D-040) over the fake binaries: a bin folder with only brew (scenario no-colima)
/// reads nothing installed with Krunkit listed; `brew install <formula>` once per formula makes each appear; a failing formula throws its
/// name with Homebrew's last line; FAKE_BREW=missing hides brew; DESK_TOOLS_DIR keeps the look inside the private folder.
@Suite struct ToolCheckTests {
    @Test(.enabled(if: ColimaIntegrationTests.built, "build the fakes first"))
    func CASE_ENG_32_toolCheckAndInstallOverTheFakes() async throws {
        let home = "/tmp/dk-tools-it-\(UUID().uuidString.prefix(8).lowercased())"
        defer { try? FileManager.default.removeItem(atPath: home) }
        let bin = home + "/bin"
        try FileManager.default.createDirectory(atPath: bin, withIntermediateDirectories: true)
        let fake = ColimaIntegrationTests.binDir.appending(path: "fake-colima").path(percentEncoded: false)
        for tool in ["limactl", "brew"] { try FileManager.default.createSymbolicLink(atPath: bin + "/" + tool, withDestinationPath: fake) }
        var env = ["PATH": bin + ":/usr/bin:/bin", "COLIMA_HOME": home + "/colima", "FAKE_COLIMA_SPEED": "fast", "COLIMA_PATH": bin + "/colima",
                   "DESK_NO_DEFAULT_COLIMA": "1", "DESK_TOOLS_DIR": bin, "FAKE_HOST_ARCH": "arm64", "FAKE_HOST_MACOS": "15"]
        func check() -> ToolCheck {
            let cli = ColimaCLI(override: bin + "/colima", environment: env)
            let probe = EngineCapabilityProbe(environment: env, colimaExecutable: { URL(filePath: bin + "/colima") }, colimaVersion: { try? await cli.version() })
            return ToolCheck(probe: probe, colimaExecutable: { URL(filePath: bin + "/colima") }, colimaVersion: { try? await cli.version() })
        }
        let none = await check().detect()
        #expect(none.missing == [.colima, .docker, .krunkit] && none.brewPath == bin + "/brew")
        // One formula fails: the error names it with Homebrew's last line.
        var failEnv = env
        failEnv["FAKE_BREW_FAIL"] = "docker"
        do {
            for try await _ in HomebrewInstaller.run(brew: URL(filePath: bin + "/brew"), formula: "docker", environment: failEnv) {}
            Issue.record("brew install docker should fail")
        } catch let error as DeskError {
            #expect(error.message.contains("brew install docker failed") && error.message.contains("Failed to download resource"))
        }
        for formula in ["colima", "docker", "krunkit"] {
            var lines: [String] = []
            for try await line in HomebrewInstaller.run(brew: URL(filePath: bin + "/brew"), formula: formula, environment: env) { lines.append(line) }
            #expect(lines.last?.contains("/Cellar/\(formula)/") == true)
        }
        let all = await check().detect()
        #expect(all.missing.isEmpty && all.found[.colima]?.version == "0.10.3" && all.found[.docker]?.version == "28.5.1")
        #expect(all.found[.krunkit]?.version == "1.3.2")
        env["FAKE_BREW"] = "missing"
        #expect(await check().detect().brewPath == nil)
        env["FAKE_HOST_ARCH"] = "x86_64"
        try FileManager.default.removeItem(atPath: bin + "/colima")
        #expect(await check().detect().tools == [.colima, .docker])
    }
}
