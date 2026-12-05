import ArgumentParser
import DeskKit
@testable import DeskCLI
import Testing

/// volumes-networks-engine S15 and S16: how `cdesk volumes` reads its arguments; the full flow runs in Scripts/e2e/flows/volumes-networks-engine.yaml.
@Suite struct VolumesCommandTests {
    @Test func S15_tableAndJSON() throws {
        let list = try #require(try CDesk.parseAsRoot(["volumes", "ls", "--json"]) as? VolumesCommand.List)
        #expect(list.global.json && list.target.machine == "default")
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
}
