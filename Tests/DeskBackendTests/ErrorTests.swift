import DeskBackend
import DeskKit
import Foundation
import Testing

@Suite struct ErrorTests {
    @Test
    func CASE_BKD_17_commonProblems() async throws {
        let rig = Rig()
        await #expect(throws: DeskError.machineNotFound("ghost")) { try await rig.clients.machines.details("ghost") }
        await #expect(throws: DeskError.machineNotRunning("work")) { try await rig.clients.containers.list("work") }
        let missing = Backend().clients
        await #expect(throws: DeskError.colimaNotInstalled) { try await missing.machines.list() }
        await #expect(throws: DeskError.colimaNotInstalled) { try await missing.machines.start("default") }
        #expect(DeskError.colimaNotInstalled.recovery == "Install it with Homebrew: brew install colima")
    }

    @Test
    func CASE_BKD_17_kubernetesOffAndNoDocker() async throws {
        let rig = Rig()
        await #expect(throws: DeskError.kubernetesOff("default")) { try await rig.clients.kube.pods("default", nil) }
        var machines = Golden.machines
        machines[0].runtime = .containerd
        let containerd = Rig(machines: machines)
        do {
            _ = try await containerd.clients.images.list("default")
            Issue.record("no error")
        } catch {
            #expect((error as? DeskError)?.message == "Machine default runs containerd, not Docker")
        }
    }

    @Test
    func CASE_BKD_17_invalidMachineName() async throws {
        let rig = Rig()
        await #expect(throws: DeskError.self) { try await rig.clients.machines.create(MachineConfig(name: "bad name")) }
        #expect(await rig.colima.count("create") == 0)
    }

    @Test
    func CASE_BKD_18_adapterErrorsAreWrapped() async throws {
        let rig = Rig()
        await rig.docker.fail("containers", with: FakeFailure(message: "socket closed"))
        do {
            _ = try await rig.clients.containers.list("default")
            Issue.record("no error")
        } catch {
            let desk = try #require(error as? DeskError)
            #expect(desk.code == .unknown && desk.message == "socket closed")
        }
        #expect(DeskError.backend(CancellationError()) == DeskError(.cancelled, "Cancelled"))
        #expect(DeskError.backend(URLError(.cancelled)).code == .cancelled)
    }
}
