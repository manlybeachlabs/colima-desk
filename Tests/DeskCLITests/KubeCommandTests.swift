import ArgumentParser
import DeskCLI
import Foundation
import Testing

@Suite struct KubeCommandTests {
    @Test func S19_cliParsesAndPrints() throws {
        let pods = try CDesk.parseAsRoot(["kube", "pods", "--json", "-m", "work", "-n", "shop"])
        let command = try #require(pods as? KubeCommand.Pods)
        #expect(command.global.json)
        #expect(command.target.machine == "work" && command.target.namespace == "shop")

        let defaults = try #require(try CDesk.parseAsRoot(["kube", "services"]) as? KubeCommand.Services)
        #expect(defaults.target.machine == "default" && defaults.target.namespace == nil)

        let delete = try #require(try CDesk.parseAsRoot(["kube", "delete", "pod", "web-1", "-n", "default"]) as? KubeCommand.Delete)
        #expect(delete.name == "web-1" && delete.namespace == "default")

        let forward = try #require(try CDesk.parseAsRoot(["kube", "forward", "web", "80", "--local-port", "8080", "--no-wait"]) as? KubeCommand.Forward)
        #expect(forward.service == "web" && forward.localPort == 8080 && forward.noWait)

        let logs = try #require(try CDesk.parseAsRoot(["kube", "logs", "web-1", "--limit", "5", "-f"]) as? KubeCommand.Logs)
        #expect(logs.pod == "web-1" && logs.limit == 5 && logs.follow)

        #expect(throws: (any Error).self) { try CDesk.parseAsRoot(["kube", "delete", "node", "x"]) }
    }

    @Test func S19_ageWords() {
        let now = Date(timeIntervalSince1970: 1_000_000)
        #expect(KubeCommand.age(now.addingTimeInterval(-30), now: now) == "30s")
        #expect(KubeCommand.age(now.addingTimeInterval(-600), now: now) == "10m")
        #expect(KubeCommand.age(now.addingTimeInterval(-7200), now: now) == "2h")
        #expect(KubeCommand.age(now.addingTimeInterval(-172_800), now: now) == "2d")
    }
}
