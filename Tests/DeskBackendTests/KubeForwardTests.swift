import DeskKit
import Foundation
import Testing

@testable import DeskBackend

@Suite struct KubeForwardTests {
    private func rig() -> Rig {
        var machines = Golden.machines
        machines.append(Machine(name: "k8s", status: .running, kubernetes: true, dockerSocket: "/tmp/dk-test/k8s/docker.sock"))
        return Rig(machines: machines)
    }

    /// A forward whose kubectl died is no longer listed, and the client says why.
    @Test func kube_engine_S20_forwardThatDiesLeavesTheList() async throws {
        let rig = rig()
        let kube = rig.clients.kube
        let forward = try await kube.portForward("k8s", "default", "web", 80, nil)
        #expect(try await kube.portForwards() == [forward])
        await rig.kube.die(forward.id, said: "error: lost connection to pod")
        #expect(try await kube.portForwards().isEmpty)
        #expect(await kube.portForwardFailure(forward.id) == "error: lost connection to pod")
        // Stopping a forward that already ended is not an error.
        try await kube.stopPortForward(forward.id)
    }

    /// The app quitting stops every forward.
    @Test func kube_engine_S21_stopAllForwards() async throws {
        let rig = rig()
        let kube = rig.clients.kube
        _ = try await kube.portForward("k8s", "default", "web", 80, nil)
        await kube.stopAllPortForwards()
        #expect(try await kube.portForwards().isEmpty)
        #expect(await rig.kube.calls.contains("unforward-all"))
    }
}
