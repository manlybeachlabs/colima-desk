import DeskBackend
import DeskKit
import Foundation
import Testing

@Suite struct StoreTests {
    @Test
    func CASE_BKD_01_refreshListsMachines() async throws {
        let rig = Rig()
        let machines = try await rig.backend.refreshMachines()
        #expect(machines.map(\.name) == ["default", "work"])
        let state = await rig.backend.store.state
        #expect(state.machines.map(\.status) == [.running, .stopped])
        #expect(state.byName.keys.sorted() == ["default", "work"])
        #expect(state.refreshed != nil)
    }

    @Test
    func CASE_BKD_02_runningMachineHoldsDockerObjects() async throws {
        let rig = Rig()
        try await rig.backend.refresh(machine: "default")
        let entry = try #require(await rig.backend.store.state[machine: "default"])
        #expect(entry.containers.map(\.name) == ["shop-web-1", "shop-db-1", "redis"])
        #expect(entry.images.count == 1)
        #expect(entry.volumes.map(\.name) == ["shop_db"])
        #expect(entry.networks.map(\.name) == ["bridge", "shop_default"])
        #expect(entry.problem == nil)
        #expect(entry.refreshed != nil)
    }

    @Test
    func CASE_BKD_03_stoppedMachineHasProblem() async throws {
        let rig = Rig()
        try await rig.backend.refresh(machine: "work")
        let entry = try #require(await rig.backend.store.state[machine: "work"])
        #expect(entry.containers.isEmpty)
        #expect(entry.problem?.message == "Machine work is not running")
        #expect(await rig.docker.count("containers") == 0)
    }

    @Test
    func CASE_BKD_04_kubernetesMachineHoldsPods() async throws {
        var machines = Golden.machines
        machines[0].kubernetes = true
        let rig = Rig(machines: machines)
        try await rig.backend.refresh(machine: "default")
        let entry = try #require(await rig.backend.store.state[machine: "default"])
        #expect(entry.pods.map(\.id) == ["default/web-1", "kube-system/coredns-1"])
        #expect(await rig.kube.calls == ["pods@colima"])
    }

    @Test
    func CASE_BKD_01_storePublishesChanges() async throws {
        let rig = Rig()
        var updates = rig.backend.store.updates().makeAsyncIterator()
        let first = await updates.next()
        #expect(first?.machines.isEmpty == true)
        try await rig.backend.refreshMachines()
        let second = await updates.next()
        #expect(second?.machines.count == 2)
    }
}

@Suite struct StorePartialTests {
    @Test
    func CASE_BKD_02_oneFailingListDoesNotHideTheOthers() async throws {
        let rig = Rig()
        await rig.docker.fail("volumes", with: DeskError.notBuiltYet)
        try await rig.backend.refresh(machine: "default")
        let entry = try #require(await rig.backend.store.state[machine: "default"])
        #expect(entry.containers.count == 3 && entry.images.count == 1 && entry.networks.count == 2)
        #expect(entry.volumes.isEmpty && entry.problem == nil)
    }
}
