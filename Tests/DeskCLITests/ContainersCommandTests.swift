import ArgumentParser
import DeskKit
import Foundation
@testable import DeskCLI
import Testing

/// containers-engine S17 to S19: how `cdesk containers` reads its arguments (the full flow runs in Scripts/e2e/flows/containers-engine.yaml).
@Suite struct ContainersCommandTests {
    @Test func S17_lsReadsItsOptions() throws {
        let command = try CDesk.parseAsRoot(["containers", "ls", "--all", "--project", "shop", "-m", "work", "--json"])
        let list = try #require(command as? ContainersCommand.List)
        #expect(list.all && list.project == "shop" && list.machine.machine == "work" && list.global.json)
    }

    @Test func S18_actionsTakeIdsOrAProject() throws {
        #expect(try CDesk.parseAsRoot(["containers", "stop", "a", "b"]) is ContainersCommand.Stop)
        #expect(try CDesk.parseAsRoot(["containers", "rm", "-f", "--project", "shop"]) is ContainersCommand.Remove)
        #expect(try CDesk.parseAsRoot(["containers", "inspect", "web"]) is ContainersCommand.Inspect)
    }

    @Test func S19_execTakesTheCommandAfterTheDashes() throws {
        let exec = try #require(try CDesk.parseAsRoot(["containers", "exec", "web", "--", "ls", "-l", "/etc"]) as? ContainersCommand.Exec)
        #expect(exec.container == "web" && exec.command == ["ls", "-l", "/etc"])
        let logs = try #require(try CDesk.parseAsRoot(["containers", "logs", "--tail", "20", "-f", "web"]) as? ContainersCommand.Logs)
        #expect(logs.follow && logs.tail == "20")
    }

    // L-21: containers, stats and files default to the first running machine, like images, volumes and networks.
    @Test func S20_machineDefaultsToFirstRunningMachine() async throws {
        let old = CLIRuntime.make
        defer { CLIRuntime.make = old }
        var machinesClient = MachinesClient()
        machinesClient.list = { [Machine(name: "default", status: .stopped), Machine(name: "work", status: .running)] }
        let clients = DeskClients(machines: machinesClient, containers: ContainersClient(), exec: ExecClient(), stats: StatsClient(),
                                  archive: ArchiveClient(), images: ImagesClient(), volumes: VolumesClient(), networks: NetworksClient(), kube: KubeClient(),
                                  context: ContextClient(), settings: SettingsClient(), system: SystemClient(), operations: OperationsClient())
        CLIRuntime.make = { clients }
        let list = try #require(try CDesk.parseAsRoot(["containers", "ls"]) as? ContainersCommand.List)
        #expect(list.machine.machine == nil)
        #expect(try await list.machine.resolve() == "work")
        let stats = try #require(try CDesk.parseAsRoot(["stats"]) as? StatsCommand)
        #expect(try await stats.target.resolve() == "work")
        let files = try #require(try CDesk.parseAsRoot(["files", "ls", "web"]) as? FilesCommand.List)
        #expect(try await files.target.resolve() == "work")
        let named = try #require(try CDesk.parseAsRoot(["containers", "stop", "-m", "default", "web"]) as? ContainersCommand.Stop)
        #expect(try await named.machine.resolve() == "default")
    }

    // L-22: `kill --signal`.
    @Test func S21_killTakesASignal() async throws {
        let kill = try #require(try CDesk.parseAsRoot(["containers", "kill", "--signal", "term", "web"]) as? ContainersCommand.Kill)
        #expect(kill.signal == "term")
        #expect(try normalizedSignal("term") == "SIGTERM")
        #expect(try normalizedSignal("SIGHUP") == "SIGHUP")
        #expect(try normalizedSignal("9") == "9")
        #expect(throws: DeskError.self) { try normalizedSignal("no way") }
        #expect(throws: DeskError.self) { try normalizedSignal("0") }

        var seen: [String] = []
        let box = Box()
        var containers = ContainersClient()
        containers.kill = { _, id in box.add("kill:\(id)") }
        containers.killSignal = { _, id, signal in box.add("signal:\(id):\(signal)") }
        let results = try await ContainerOps.run(containers, machine: "m", action: .kill, project: nil, ids: ["a"], force: false, signal: "SIGTERM")
        #expect(results.first?.outcome == .done)
        let plain = try await ContainerOps.run(containers, machine: "m", action: .kill, project: nil, ids: ["b"], force: false)
        #expect(plain.first?.outcome == .done)
        seen = box.items
        #expect(seen == ["signal:a:SIGTERM", "kill:b"])
    }
}

private final class Box: @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String] = []
    func add(_ value: String) { lock.lock(); values.append(value); lock.unlock() }
    var items: [String] { lock.lock(); defer { lock.unlock() }; return values }
}
