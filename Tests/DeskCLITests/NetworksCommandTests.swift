import ArgumentParser
import DeskKit
@testable import DeskCLI
import Testing

/// volumes-networks-engine S17 and S18: how `cdesk networks` reads its arguments and reports errors.
@Suite struct NetworksCommandTests {
    @Test func S17_commands() throws {
        #expect(try CDesk.parseAsRoot(["networks", "ls"]) is NetworksCommand.List)
        let inspect = try #require(try CDesk.parseAsRoot(["networks", "inspect", "bridge", "--json"]) as? NetworksCommand.Inspect)
        #expect(inspect.name == "bridge" && inspect.global.json)
        let create = try #require(try CDesk.parseAsRoot(["networks", "create", "--driver", "overlay", "back"]) as? NetworksCommand.Create)
        #expect(create.driver == "overlay" && create.name == "back")
        #expect(try CDesk.parseAsRoot(["networks", "rm", "back"]) is NetworksCommand.Remove)
    }

    @Test func S18_errors() throws {
        let global = try #require(try CDesk.parseAsRoot(["networks", "ls"]) as? NetworksCommand.List).global
        let code = Output.fail(DeskError(.inUse, "network is in use", recovery: "Stop the containers first"), global)
        #expect(code == .failure)
    }
}
