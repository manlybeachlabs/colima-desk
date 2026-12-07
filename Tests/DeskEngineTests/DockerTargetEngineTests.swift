@testable import DeskEngine
import DeskKit
import Foundation
import Testing

/// T7 on the engine: `--activate` for the chosen machine, the context written back, the choice stored apart from the settings.
@Suite struct DockerTargetEngineTests {
    /// CASE-DTGT-04: start and restart pass `--activate=true` only when asked (the chosen machine), never save the config.
    @Test func CASE_DTGT_04_activateFlag() async throws {
        let runner = ColimaScriptedRunner { _ in nil }
        try await ColimaCLI.scripted(runner).start("default", activate: true) { _ in }
        try await ColimaCLI.scripted(runner).restart("work", activate: false) { _ in }
        try await ColimaCLI.scripted(runner).restart("default", activate: true) { _ in }
        #expect(runner.recorded == [["start", "--profile", "default", "--activate=true", "--save-config=false"],
                                    ["stop", "--profile", "work"], ["start", "--profile", "work", "--activate=false", "--save-config=false"],
                                    ["stop", "--profile", "default"], ["start", "--profile", "default", "--activate=true", "--save-config=false"]])
    }

    /// CASE-DTGT-05: the chosen machine's context back as Colima writes it (name, endpoint in COLIMA_HOME, description), current;
    /// an existing one is kept; the choice survives a settings save.
    @Test func CASE_DTGT_05_restoreContextAndChoice() async throws {
        let home = PrivateHome()
        defer { home.remove() }
        let colima = home.root + "/c"
        let environment = HostEnvironment(variables: ["HOME": home.root, "DOCKER_CONFIG": home.docker, "KUBECONFIG": home.kube, "COLIMA_HOME": colima],
                                          home: home.root)
        let adapter = SystemAdapter(environment: environment, settingsSuite: home.suite, loginItem: FakeLoginItem())
        try await adapter.restoreColimaContext("default")
        let contexts = try await adapter.dockerContexts()
        #expect(contexts.first(where: \.isCurrent)?.name == "colima")
        #expect(contexts.first { $0.name == "colima" }?.endpoint == "unix://\(colima)/default/docker.sock")
        let meta = try String(contentsOfFile: "\(home.docker)/contexts/meta/\(SHA256Hex.hex("colima"))/meta.json", encoding: .utf8)
        #expect(meta.contains(#""Description":"colima""#))
        // An existing context is not rewritten (the pilot's "when missing"); it is made current.
        home.addDockerContext("colima-work", host: "unix:///elsewhere.sock")
        try await adapter.restoreColimaContext("work")
        #expect(try await adapter.dockerContexts().first { $0.isCurrent }?.endpoint == "unix:///elsewhere.sock")
        // The choice is its own key: a settings save does not drop it.
        await adapter.setDockerChoice("colima")
        try await adapter.saveSettings(DeskSettings(refreshSeconds: 9))
        #expect(await adapter.dockerChoice() == "colima")
        await adapter.setDockerChoice(nil)
        #expect(await adapter.dockerChoice() == nil)
    }
}
