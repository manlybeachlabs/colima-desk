import Foundation
import Testing

/// fake-kubectl and the VM shell's `sudo k3s kubectl` behave like the real tools (D-029).
@Suite struct KubectlFakeTests {
    @Test func deleteServiceRemovesItAndRepeatsFail() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        #expect(env.kubectl("delete", "service", "api", "-n", "default").out == "service \"api\" deleted\n")
        #expect(!env.kubectl("get", "services", "-n", "default", "-o", "name").out.contains("service/api"))
        let again = env.kubectl("delete", "service", "api", "-n", "default")
        #expect(again.code == 1 && again.err.contains("(NotFound)"))
    }

    @Test func portForwardRefusesAServicePortTheServiceDoesNotHave() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let r = env.kubectl("port-forward", "-n", "default", "service/web", "18999:9999")
        #expect(r.code == 1)
        #expect(r.err.contains("error: Service web does not have a service port 9999"))
    }

    @Test func logsPreviousOnlyForARestartedContainer() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let names = env.kubectl("get", "pods", "-n", "default", "-o", "name", "--no-headers").out.split(whereSeparator: \.isNewline).map { String($0.dropFirst(4)) }
        let api = names.first { $0.hasPrefix("api-") }!
        let web = names.first { $0.hasPrefix("web-") }!
        #expect(env.kubectl("logs", "--previous", "-n", "default", api, "--tail=2").out.split(whereSeparator: \.isNewline).count == 2)
        let none = env.kubectl("logs", "-p", "-n", "default", web)
        #expect(none.code == 1 && none.err.contains("previous terminated container"))
    }

    @Test func acceptsARequestTimeoutLikeKubectl() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        #expect(env.kubectl("get", "namespaces", "-o", "json", "--request-timeout=20s").code == 0)
    }

    @Test func sshRunsTheMachinesOwnKubectl() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let r = env.colima("ssh", "--", "sudo", "k3s", "kubectl", "get", "pods", "-n", "default", "-o", "json", "--request-timeout=20s")
        #expect(r.code == 0)
        #expect(r.out.contains("\"web-7d4b9c8f6d-2xkqj\""))
        let delete = env.colima("ssh", "--", "sudo", "k3s", "kubectl", "delete", "service", "api", "-n", "default")
        #expect(delete.out == "service \"api\" deleted\n")
    }

    @Test func sshWithoutKubernetesHasNoK3s() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        _ = env.colima("list")
        let r = env.colima("ssh", "--", "sudo", "k3s", "kubectl", "get", "pods")
        #expect(r.code != 0 && r.err.contains("k3s: command not found"))
    }
}
