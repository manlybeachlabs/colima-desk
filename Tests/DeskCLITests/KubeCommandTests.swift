import ArgumentParser
@testable import DeskCLI
import DeskKit
import Foundation
import Testing

@Suite struct KubeCommandTests {
    @Test func S19_cliParsesAndPrints() throws {
        let pods = try CDesk.parseAsRoot(["kube", "pods", "--json", "-m", "work", "-n", "shop"])
        let command = try #require(pods as? KubeCommand.Pods)
        #expect(command.global.json)
        #expect(command.target.machineOption.machine == "work" && command.target.namespace == "shop")

        let defaults = try #require(try CDesk.parseAsRoot(["kube", "services"]) as? KubeCommand.Services)
        #expect(defaults.target.machineOption.machine == nil && defaults.target.namespace == nil)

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

    @Test func S19_forwardJsonCarriesTheURL() throws {
        let forward = PortForward(id: "pf-1", machine: "default", namespace: "default", service: "web", localPort: 18081, remotePort: 80)
        let data = try JSONEncoder().encode(ForwardResult(forward))
        let object = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(object["url"] as? String == "http://localhost:18081")
        #expect(object["service"] as? String == "web" && object["localPort"] as? Int == 18081 && object["remotePort"] as? Int == 80)
    }

    @Test func S19_logsPreviousAndDeleteForce() throws {
        let logs = try #require(try CDesk.parseAsRoot(["kube", "logs", "web-1", "--previous", "--limit", "20"]) as? KubeCommand.Logs)
        #expect(logs.previous && logs.limit == 20)
        let delete = try #require(try CDesk.parseAsRoot(["kube", "delete", "service", "web", "--force"]) as? KubeCommand.Delete)
        #expect(delete.force && delete.kind == .service)
        let plain = try #require(try CDesk.parseAsRoot(["kube", "delete", "service", "web"]) as? KubeCommand.Delete)
        #expect(!plain.force && !plain.yes)
    }

    /// kube-engine-S20: `cdesk kube forward` ends with kubectl's words when the forward dies.
    @Test func S20_forwardCommandFailsWhenTheForwardDies() async {
        let forward = PortForward(id: "pf-1", machine: "default", namespace: "default", service: "web", localPort: 18081, remotePort: 80)
        let client = KubeClient(
            namespaces: { _ in [] }, pods: { _, _ in [] }, services: { _, _ in [] },
            logs: { _, _, _, _ in .finished() }, logsTail: { _, _, _, _, _, _ in .finished() },
            delete: { _, _, _, _ in }, portForward: { _, _, _, _, _ in forward }, stopPortForward: { _ in },
            portForwards: { [] }, // the forward is gone
            portForwardFailure: { _ in "error: lost connection to pod" }, stopAllPortForwards: {},
            exec: { _, _, _, _, _ in throw DeskError.notBuiltYet }, top: { _, _, _ in .noMetricsServer })
        await #expect {
            try await KubeCommand.Forward.hold(client, forward, poll: .milliseconds(10))
        } throws: {
            ($0 as? DeskError)?.message.contains("error: lost connection to pod") == true
        }
    }
}
