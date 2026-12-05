import ArgumentParser
import DeskKit
@testable import DeskCLI
import Testing

/// context-settings-engine S19: `cdesk context use` on fake clients; the full flow runs in Scripts/e2e/flows/context-settings-engine.yaml.
@Suite(.serialized) struct ContextCommandTests {
    final class Recorder: @unchecked Sendable { var docker: [String] = []; var kube: [String] = []; var current = "default" }

    static func clients(machines: [String], docker: [String], kube: [String], recorder: Recorder, failKube: Bool = false) -> DeskClients {
        var machinesClient = MachinesClient()
        machinesClient.list = { machines.map { Machine(name: $0, status: .running) } }
        var context = ContextClient()
        context.dockerContexts = { docker.map { DeskContext(name: $0, endpoint: "unix:///x", isCurrent: $0 == recorder.current) } }
        context.kubeContexts = { kube.map { DeskContext(name: $0, endpoint: "https://x") } }
        context.useDocker = { recorder.docker.append($0); recorder.current = $0 }
        context.useKube = { name in
            if failKube { throw DeskError(.commandFailed, "kubeconfig is read-only") }
            recorder.kube.append(name)
        }
        return DeskClients(machines: machinesClient, containers: ContainersClient(), exec: ExecClient(), stats: StatsClient(), archive: ArchiveClient(),
                           images: ImagesClient(), volumes: VolumesClient(), networks: NetworksClient(), kube: KubeClient(), context: context,
                           settings: SettingsClient(), system: SystemClient(), operations: OperationsClient())
    }

    static func use(_ machine: String, _ clients: DeskClients) async throws {
        try await RuntimeLock.shared.with(clients) {
            var command = try #require(try CDesk.parseAsRoot(["context", "use", machine]) as? ContextCommand.Use)
            try await command.run()
        }
    }

    @Test func context_settings_engine_S19_useSwitchesDockerAndKube() async throws {
        let recorder = Recorder()
        try await Self.use("work", Self.clients(machines: ["default", "work"], docker: ["default", "colima", "colima-work"], kube: ["colima-work"], recorder: recorder))
        #expect(recorder.docker == ["colima-work"] && recorder.kube == ["colima-work"])
    }

    @Test func context_settings_engine_S19_useDefaultMeansColima() async throws {
        let recorder = Recorder()
        try await Self.use("default", Self.clients(machines: ["default"], docker: ["default", "colima"], kube: [], recorder: recorder))
        #expect(recorder.docker == ["colima"] && recorder.kube.isEmpty)
    }

    /// A machine that exists but has no context yet is not "no such machine".
    @Test func context_settings_engine_S19_machineWithoutContext() async throws {
        let recorder = Recorder()
        let clients = Self.clients(machines: ["default"], docker: ["default"], kube: [], recorder: recorder)
        await #expect(throws: (any Error).self) { try await Self.use("default", clients) }
        #expect(recorder.docker.isEmpty)
    }

    @Test func context_settings_engine_S19_unknownMachine() async throws {
        let recorder = Recorder()
        let clients = Self.clients(machines: ["default"], docker: ["default", "colima"], kube: [], recorder: recorder)
        await #expect(throws: (any Error).self) { try await Self.use("nosuch", clients) }
        #expect(recorder.docker.isEmpty)
    }

    /// The kube write fails: Docker goes back where it was.
    @Test func context_settings_engine_S19_kubeFailureRollsDockerBack() async throws {
        let recorder = Recorder()
        let clients = Self.clients(machines: ["work"], docker: ["default", "colima-work"], kube: ["colima-work"], recorder: recorder, failKube: true)
        await #expect(throws: (any Error).self) { try await Self.use("work", clients) }
        #expect(recorder.docker == ["colima-work", "default"] && recorder.current == "default")
    }
}
