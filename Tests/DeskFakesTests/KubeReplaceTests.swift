import DeskFakes
import DeskKit
import Foundation
import Testing

/// Seen on the real tools (phase M4r): a cluster replaces a pod its controller owns as soon as it is deleted. The in-process world does the same
/// as fake-kubectl: a StatefulSet's pod keeps its name, a ReplicaSet's gets a new suffix.
@Suite struct KubeReplaceTests {
    @Test func deletedPodsAreReplacedLikeOnACluster() async throws {
        let world = World(scenario: .k8sOn, delay: .zero, tick: .milliseconds(1))
        let kube = world.clients.kube
        let before = try await kube.pods(machine: "default", namespace: nil)
        try await kube.delete(machine: "default", kind: .pod, namespace: "default", name: "redis-0")
        let afterRedis = try await kube.pods(machine: "default", namespace: nil)
        #expect(afterRedis.count == before.count)
        #expect(afterRedis.contains { $0.namespace == "default" && $0.name == "redis-0" })
        try await kube.delete(machine: "default", kind: .pod, namespace: "default", name: "web-7d4b9c8f6d-2xkqj")
        let afterWeb = try await kube.pods(machine: "default", namespace: nil)
        #expect(afterWeb.count == before.count)
        #expect(!afterWeb.contains { $0.name == "web-7d4b9c8f6d-2xkqj" })
        #expect(afterWeb.contains { $0.name.hasPrefix("web-7d4b9c8f6d-") && $0.name != "web-7d4b9c8f6d-q8w7n" })
    }
}
