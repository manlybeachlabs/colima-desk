import ArgumentParser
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
}
