import ArgumentParser
import DeskKit
import Synchronization
@testable import DeskCLI
import Testing

/// volumes-networks-engine S15 and S16: how `cdesk volumes` reads its arguments; the full flow runs in Scripts/e2e/flows/volumes-networks-engine.yaml.
@Suite(.serialized) struct VolumesCommandTests {
    @Test func S15_tableAndJSON() throws {
        let list = try #require(try CDesk.parseAsRoot(["volumes", "ls", "--json"]) as? VolumesCommand.List)
        #expect(list.global.json && list.target.machine == nil)
        #expect(VolumesCommand.size(Volume(name: "a", created: .now, sizeBytes: nil)) == "-")
        #expect(VolumesCommand.size(Volume(name: "a", created: .now, sizeBytes: 0)) != "-")
    }

    @Test func S16_commands() throws {
        let create = try #require(try CDesk.parseAsRoot(["volumes", "create", "data", "-m", "work"]) as? VolumesCommand.Create)
        #expect(create.name == "data" && create.target.machine == "work")
        let remove = try #require(try CDesk.parseAsRoot(["volumes", "rm", "-f", "data"]) as? VolumesCommand.Remove)
        #expect(remove.force && remove.name == "data")
        #expect(try CDesk.parseAsRoot(["volumes", "prune"]) is VolumesCommand.Prune)
    }

    // m3-rev-3-07: the CLI shares the New Volume sheet's name rule (DeskKit's VolumeName).
    @Test func S30_volumeNameRuleIsShared() {
        #expect(VolumeName.problem(for: "a b") == "Use letters, digits, dot, dash and underscore only")
        #expect(VolumeName.problem(for: "x") == "Use at least two characters")
        #expect(VolumeName.problem(for: "-ab") == "Start with a letter or a digit")
        #expect(VolumeName.problem(for: "shop_db-data", existing: ["shop_db-data"]) == "A volume named shop_db-data already exists")
        #expect(VolumeName.problem(for: "shop_db-data.1") == nil)
    }

    // b-rev-3-02: prune asks first; --force/--yes skips the question; --json needs --force.
    @Test func S24_pruneAsksFirst() throws {
        let plain = try #require(try CDesk.parseAsRoot(["volumes", "prune"]) as? VolumesCommand.Prune)
        #expect(!plain.confirmation.force)
        for flag in ["--force", "-f", "--yes", "-y"] {
            let forced = try #require(try CDesk.parseAsRoot(["volumes", "prune", flag]) as? VolumesCommand.Prune)
            #expect(forced.confirmation.force)
        }
        let asked = Mutex(0)
        ConfirmOptions.readAnswer = { asked.withLock { $0 += 1 }; return "n" }
        let error = #expect(throws: DeskError.self) { try plain.confirmation.confirm("Remove?", json: false) }
        #expect(error?.code == .cancelled && asked.withLock { $0 } == 1)
        ConfirmOptions.readAnswer = { "y" }
        try plain.confirmation.confirm("Remove?", json: false)
        ConfirmOptions.readAnswer = { nil }
        #expect(throws: DeskError.self) { try plain.confirmation.confirm("Remove?", json: false) }
        let json = #expect(throws: DeskError.self) { try plain.confirmation.confirm("Remove?", json: true) }
        #expect(json?.code == .invalidInput && json?.recovery?.contains("--force") == true)
        ConfirmOptions.readAnswer = { readLine() }
    }

    // b-rev-3-09: without --machine the first running machine is used.
    @Test func S25_defaultIsFirstRunningMachine() async throws {
        func runtime(_ machines: [Machine]) -> DeskClients {
            var machinesClient = MachinesClient()
            machinesClient.list = { machines }
            let clients = DeskClients(machines: machinesClient, containers: ContainersClient(), exec: ExecClient(), stats: StatsClient(),
                                      archive: ArchiveClient(), images: ImagesClient(), volumes: VolumesClient(), networks: NetworksClient(), kube: KubeClient(),
                                      context: { var c = ContextClient(); c.dockerContexts = { [] }; return c }(), settings: SettingsClient(), system: SystemClient(), operations: OperationsClient())
            return clients
        }
        let option = try #require(try CDesk.parseAsRoot(["volumes", "ls"]) as? VolumesCommand.List).target
        let named = try #require(try CDesk.parseAsRoot(["volumes", "ls", "-m", "default"]) as? VolumesCommand.List).target
        let running = runtime([Machine(name: "default", status: .stopped), Machine(name: "work", status: .running)])
        #expect(try await RuntimeLock.shared.with(running) { try await option.resolve() } == "work")
        #expect(try await RuntimeLock.shared.with(running) { try await named.resolve() } == "default")
        let none = runtime([Machine(name: "default", status: .stopped)])
        let error = await #expect(throws: DeskError.self) { try await RuntimeLock.shared.with(none) { try await option.resolve() } }
        #expect(error?.code == .machineNotFound)
    }
}
