import DeskKit
import Foundation
import Testing

/// m3-rev-4-08: the app's "use this machine" switches Docker and Kubernetes like `cdesk context use`, with one sentence.
@Suite struct UseMachineContextTests {
    final class Log: @unchecked Sendable { var docker: [String] = []; var kube: [String] = []; var current = "default" }

    private func client(_ log: Log, kube: [String], failKube: Bool = false) -> ContextClient {
        var context = ContextClient()
        context.dockerContexts = { ["default", "colima", "colima-work"].map { DeskContext(name: $0, endpoint: "unix:///x", isCurrent: $0 == log.current) } }
        context.kubeContexts = { kube.map { DeskContext(name: $0, endpoint: "https://x") } }
        context.useDocker = { log.docker.append($0); log.current = $0 }
        context.useKube = { name in
            if failKube { throw DeskError(.commandFailed, "kubeconfig is read-only") }
            log.kube.append(name)
        }
        return context
    }

    @Test func CASE_SET_22_switchesDockerAndKubeWithOneSentence() async throws {
        let log = Log()
        let result = try await client(log, kube: ["colima-work"]).useMachineContext("colima-work")
        #expect(log.docker == ["colima-work"] && log.kube == ["colima-work"])
        #expect(result.sentence == "docker and kubectl commands now go to work.")
        let dockerOnly = try await client(Log(), kube: []).useMachineContext("colima")
        #expect(dockerOnly.sentence == "docker commands now go to default.")
    }

    @Test func CASE_SET_22_kubeFailurePutsDockerBack() async {
        let log = Log()
        await #expect(throws: (any Error).self) { try await client(log, kube: ["colima-work"], failKube: true).useMachineContext("colima-work") }
        #expect(log.docker == ["colima-work", "default"] && log.current == "default")
    }
}
