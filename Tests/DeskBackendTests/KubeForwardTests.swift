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

    /// A forward that starts while the list of forwards is being read stays listed (the real kubectl's start gave the window, phase M5):
    /// the read answers from before the start, and must not drop the new forward.
    @Test func kube_engine_S25_forwardStartedDuringAReadStaysListed() async throws {
        let rig = rig()
        let kube = rig.clients.kube
        await rig.kube.holdListing()
        let reading = Task { try await kube.portForwards() }
        while await !rig.kube.listingHeld { await Task.yield() }
        let forward = try await kube.portForward("k8s", "default", "web", 80, nil)
        await rig.kube.releaseListing()
        #expect(try await reading.value == [forward])   // the adapter answered from before the start; the new forward is kept
        #expect(try await kube.portForwards() == [forward])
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
