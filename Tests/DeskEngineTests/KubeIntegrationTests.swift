import DeskKit
import Foundation
import Testing

@testable import DeskEngine

/// The adapter on the fake kubectl of `Scripts/fake/env.sh <id> k8s-on` (the only scenario with a cluster); nil when that environment is not set.
func kubeFakeAdapter() -> KubectlAdapter? {
    let environment = ProcessInfo.processInfo.environment
    guard environment["KUBECONFIG"]?.hasPrefix("/tmp/dk-") == true, environment["FAKE_KUBE_SCENARIO"] == "k8s-on" else { return nil }
    let adapter = KubectlAdapter.discover(environment: environment)
    return adapter.kubectlPath == nil ? nil : adapter
}

/// Adapter against the running fakes (`source Scripts/fake/env.sh b-kube k8s-on`). Skipped when the fake kubectl is not on PATH.
@Suite(.enabled(if: kubeFakeAdapter() != nil, "needs the fake kubectl: source Scripts/fake/env.sh <id> k8s-on")) struct KubeIntegrationTests {
    @Test func S01_integrationPodsAndServices() async throws {
        let kube = try #require(kubeFakeAdapter())
        let pods = try await kube.pods(context: "colima", namespace: nil)
        #expect(pods.contains { $0.namespace == "kube-system" })
        #expect(try await kube.namespaces(context: "colima").contains("default"))
        #expect(try await kube.services(context: "colima", namespace: "default").isEmpty == false)
    }

    @Test func S11_integrationForward() async throws {
        let kube = try #require(kubeFakeAdapter())
        let forward = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: nil)
        #expect(forward.url.hasPrefix("http://localhost:"))
        try await kube.stopPortForward(forward.id)
    }
}
