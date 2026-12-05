import DeskKit
import Foundation
import Testing

@testable import DeskEngine

/// Adapter against the running fakes (`source Scripts/fake/env.sh b-kube k8s-on`). Skipped when the fake kubectl is not on PATH.
@Suite struct KubeIntegrationTests {
    private static func fake() -> KubectlAdapter? {
        let environment = ProcessInfo.processInfo.environment
        // The private homes of Scripts/fake/env.sh in the k8s-on scenario (the only one with a cluster).
        guard environment["KUBECONFIG"]?.hasPrefix("/tmp/dk-") == true, environment["FAKE_KUBE_SCENARIO"] == "k8s-on" else { return nil }
        let adapter = KubectlAdapter.discover(environment: environment)
        return adapter.kubectlPath == nil ? nil : adapter
    }

    @Test func S01_integrationPodsAndServices() async throws {
        guard let kube = Self.fake() else { return }
        let pods = try await kube.pods(context: "colima", namespace: nil)
        #expect(pods.contains { $0.namespace == "kube-system" })
        #expect(try await kube.namespaces(context: "colima").contains("default"))
        #expect(try await kube.services(context: "colima", namespace: "default").isEmpty == false)
    }

    @Test func S11_integrationForward() async throws {
        guard let kube = Self.fake() else { return }
        let forward = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: nil)
        #expect(forward.url.hasPrefix("http://localhost:"))
        try await kube.stopPortForward(forward.id)
    }
}
