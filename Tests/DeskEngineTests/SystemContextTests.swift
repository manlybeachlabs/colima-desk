@testable import DeskEngine
import DeskKit
import Foundation
import Testing

@Suite struct SystemContextTests {
    func seeded() -> PrivateHome {
        let home = PrivateHome()
        home.addDockerContext("colima", host: "unix:///tmp/c/default/docker.sock")
        home.addDockerContext("colima-work", host: "unix:///tmp/c/work/docker.sock")
        return home
    }

    @Test func context_settings_engine_S01_listsDockerContexts() async throws {
        let home = seeded(); defer { home.remove() }
        home.write(#"{"currentContext":"colima-work"}"#, to: home.docker + "/config.json")
        let list = try await home.adapter().dockerContexts()
        #expect(list.map(\.name) == ["default", "colima", "colima-work"])
        #expect(list.filter(\.isCurrent).map(\.name) == ["colima-work"])
        #expect(list[1].endpoint == "unix:///tmp/c/default/docker.sock")
    }

    @Test func context_settings_engine_S02_defaultCurrent() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let list = try await home.adapter().dockerContexts()
        #expect(list.map(\.name) == ["default"])
        #expect(list[0].isCurrent)
    }

    @Test func context_settings_engine_S20_environmentOverridesTheConfig() async throws {
        let home = seeded(); defer { home.remove() }
        // A stale currentContext (a machine deleted after it was activated) under DOCKER_HOST: real docker marks `default *` (phase M4r).
        home.write(#"{"currentContext":"colima-gone"}"#, to: home.docker + "/config.json")
        var variables = home.environment.variables
        variables["DOCKER_HOST"] = "unix:///tmp/c/default/docker.sock"
        let withHost = SystemAdapter(environment: HostEnvironment(variables: variables, home: home.root), settingsSuite: home.suite, loginItem: FakeLoginItem())
        #expect(try await withHost.dockerContexts().filter(\.isCurrent).map(\.name) == ["default"])
        variables["DOCKER_CONTEXT"] = "colima-work"
        let withContext = SystemAdapter(environment: HostEnvironment(variables: variables, home: home.root), settingsSuite: home.suite, loginItem: FakeLoginItem())
        #expect(try await withContext.dockerContexts().filter(\.isCurrent).map(\.name) == ["colima-work"])
        // Without either variable the config file decides, as before (a stale name: none of the list is current).
        #expect(try await home.adapter().dockerContexts().filter(\.isCurrent).isEmpty)
    }

    @Test func context_settings_engine_S03_useKeepsConfig() async throws {
        let home = seeded(); defer { home.remove() }
        home.write(#"{"auths":{"x":{}},"currentContext":"colima"}"#, to: home.docker + "/config.json")
        try await home.adapter().useDockerContext("colima-work")
        let json = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: home.docker + "/config.json"))) as? [String: Any]
        #expect(json?["currentContext"] as? String == "colima-work")
        #expect(json?["auths"] != nil)
    }

    @Test func context_settings_engine_S04_unknownRefused() async throws {
        let home = seeded(); defer { home.remove() }
        let before = #"{"currentContext":"colima"}"#
        home.write(before, to: home.docker + "/config.json")
        await #expect(throws: DeskError.self) { try await home.adapter().useDockerContext("nope") }
        do { try await home.adapter().useDockerContext("nope") } catch let error as DeskError {
            #expect(error.message.contains("nope")); #expect(error.code == .invalidInput)
        }
        #expect(try String(contentsOfFile: home.docker + "/config.json", encoding: .utf8) == before)
    }

    @Test func context_settings_engine_S05_defaultRemoves() async throws {
        let home = seeded(); defer { home.remove() }
        home.write(#"{"currentContext":"colima","x":1}"#, to: home.docker + "/config.json")
        let adapter = home.adapter()
        try await adapter.useDockerContext("default")
        let text = try String(contentsOfFile: home.docker + "/config.json", encoding: .utf8)
        #expect(!text.contains("currentContext"))
        #expect(text.contains("\"x\""))
        #expect(try await adapter.dockerContexts().first(where: \.isCurrent)?.name == "default")
    }

    @Test func context_settings_engine_S06_brokenSkipped() async throws {
        let home = seeded(); defer { home.remove() }
        home.write("{not json", to: home.docker + "/contexts/meta/\(String(repeating: "a", count: 64))/meta.json")
        let list = try await home.adapter().dockerContexts()
        #expect(list.map(\.name) == ["default", "colima", "colima-work"])
    }
}

@Suite struct SystemKubeTests {
    @Test func context_settings_engine_S07_listsKubeContexts() async throws {
        let home = PrivateHome(); defer { home.remove() }
        home.write(home.golden("kubeconfig.yaml"), to: home.kube)
        let list = try await home.adapter().kubeContexts()
        #expect(list.map(\.name) == ["colima", "colima-work"])
        #expect(list.map(\.endpoint) == ["https://127.0.0.1:6443", "https://127.0.0.1:6444"])
        #expect(list.map(\.isCurrent) == [true, false])
    }

    @Test func context_settings_engine_S08_useRewritesOneLine() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let original = home.golden("kubeconfig.yaml")
        home.write(original, to: home.kube)
        let adapter = home.adapter()
        try await adapter.useKubeContext("colima-work")
        let after = try String(contentsOfFile: home.kube, encoding: .utf8)
        let changed = zip(original.components(separatedBy: "\n"), after.components(separatedBy: "\n")).filter { $0 != $1 }
        #expect(changed.count == 1)
        #expect(after.contains("current-context: colima-work"))
        #expect(try await adapter.kubeContexts().first(where: \.isCurrent)?.name == "colima-work")
    }

    @Test func context_settings_engine_S09_unknownRefused() async throws {
        let home = PrivateHome(); defer { home.remove() }
        let original = home.golden("kubeconfig.yaml")
        home.write(original, to: home.kube)
        do { try await home.adapter().useKubeContext("nope"); Issue.record("should fail") } catch let error as DeskError {
            #expect(error.message.contains("nope"))
        }
        #expect(try String(contentsOfFile: home.kube, encoding: .utf8) == original)
    }

    @Test func context_settings_engine_S10_severalFiles() async throws {
        let home = PrivateHome(); defer { home.remove() }
        home.write(home.golden("kubeconfig.yaml"), to: home.kube)
        let second = home.root + "/k2"
        home.write("contexts:\n- context:\n    cluster: other\n    user: o\n  name: other\nclusters:\n- cluster:\n    server: https://other:1\n  name: other\n", to: second)
        let environment = HostEnvironment(variables: ["KUBECONFIG": "\(home.kube):\(second)"], home: home.root)
        let list = try await SystemAdapter(environment: environment, settingsSuite: home.suite, loginItem: FakeLoginItem()).kubeContexts()
        #expect(list.map(\.name) == ["colima", "colima-work", "other"])
        #expect(list.last?.endpoint == "https://other:1")
    }

    @Test func context_settings_engine_S11_noFile() async throws {
        let home = PrivateHome(); defer { home.remove() }
        #expect(try await home.adapter().kubeContexts().isEmpty)
    }
}

@Suite struct SystemHashTests {
    /// Docker's store names the folder of a context after the SHA-256 of its name (known vectors).
    @Test func context_settings_engine_S01_folderHash() {
        #expect(SHA256Hex.hex("") == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        #expect(SHA256Hex.hex("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    }
}
