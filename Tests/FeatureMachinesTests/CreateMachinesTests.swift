import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import DeskFakes
import Testing
@testable import FeatureMachines

/// The create the page runs (ux-r1-create-01, -10, -12; D-037): it outlives the sheet, shows a placeholder row until Colima lists the
/// machine, reads the list only on a state change, cancels with cleanup, and the first machine becomes docker's target.
@MainActor
@Suite struct CreateMachinesTests {
    private func store(machines: [Machine] = [Machine(name: "default", status: .running)],
                       tweak: @escaping (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MachinesFeature> {
        let store = TestStore(initialState: MachinesFeature.State(load: .loaded, machines: machines, selected: machines.first?.name)) {
            MachinesFeature()
        } withDependencies: {
            World(scenario: .busy20, delay: .zero, tick: .milliseconds(10)).clients.install(into: &$0)
            $0.machinesClient.list = { machines }
            $0.contextClient.dockerContexts = { [] }
            $0.date.now = Date(timeIntervalSince1970: 0)
            $0.continuousClock = TestClock()
            tweak(&$0)
        }
        store.exhaustivity = .off
        return store
    }

    /// A create Colima does not list yet shows as a placeholder row "work · Creating…".
    @Test func CASE_MCH_30_placeholderRowForAnUnlistedCreate() async {
        let store = store()
        let op = DeskOperation(kind: .create, machine: "work", state: .running)
        await store.send(.operationsUpdated([op]))
        #expect(store.state.rows.map(\.name) == ["default", "work"])
        #expect(store.state.isPlaceholder("work") && !store.state.isPlaceholder("default"))
        #expect(store.state.rowFacts(store.state.rows[1]).word == "Creating…")
        await store.skipReceivedActions(strict: false)
    }

    /// Two updates that differ only in progress lines read the list once, not once per line (ux-r1-create-12).
    @Test func CASE_MCH_31_progressLinesDoNotReloadTheList() async {
        let lists = LockIsolated(0)
        let store = store { $0.machinesClient.list = { lists.withValue { $0 += 1 }; return [Machine(name: "default", status: .running)] } }
        var op = DeskOperation(kind: .create, machine: "work", state: .running)
        await store.send(.operationsUpdated([op]))
        await store.skipReceivedActions(strict: false)
        #expect(lists.value == 1)
        op.progress = ["Starting vm…"]
        await store.send(.operationsUpdated([op]))
        op.progress.append("Provisioning docker…")
        await store.send(.operationsUpdated([op]))
        await store.skipReceivedActions(strict: false)
        #expect(lists.value == 1)
        #expect(store.state.operations["work"]?.progress.count == 2)
        op.state = .succeeded
        await store.send(.operationsUpdated([op]))
        await store.skipReceivedActions(strict: false)
        #expect(lists.value == 2)
    }

    /// The sheet's Create runs in the page; Hide closes the sheet and the create goes on; the end says "work is ready".
    @Test func CASE_MCH_32_createOutlivesTheSheet() async {
        let (gate, release) = AsyncStream<Void>.makeStream()
        let created = LockIsolated<[MachineConfig]>([])
        let store = store { $0.machinesClient.create = { config in
            created.withValue { $0.append(config) }
            for await _ in gate { break }
        } }
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.delegate(.create(MachineConfig(name: "work"))))))
        #expect(store.state.creating["work"] != nil)
        #expect(store.state.rows.map(\.name) == ["default", "work"])
        await store.send(.sheet(.presented(.delegate(.hide(name: "work"))))) { $0.sheet = nil }
        release.yield()
        await store.receive(\.createFinished)
        #expect(store.state.toast == "work is ready")
        #expect(created.value.map(\.name) == ["work"] && created.value.first?.activate == false)
        #expect(store.state.creating.isEmpty)
        await store.skipReceivedActions(strict: false)
    }

    /// No machine yet: the first machine is created with activate on, so docker commands use it (D-037, ux-r1-create-05).
    @Test func CASE_MCH_33_firstMachineActivates() async {
        let created = LockIsolated<[MachineConfig]>([])
        let store = store(machines: []) { $0.machinesClient.create = { c in created.withValue { $0.append(c) } } }
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.delegate(.create(MachineConfig(name: "default"))))))
        await store.receive(\.createFinished)
        #expect(created.value.first?.activate == true)
        #expect(store.state.toast == "default is ready. docker commands now use it.")
        await store.skipReceivedActions(strict: false)
    }

    /// Stop and Delete: the operation is cancelled, then the partly made machine is deleted with its data (S40, T4).
    @Test func CASE_MCH_34_stopCreatingCancelsThenDeletes() async {
        let log = LockIsolated<[String]>([])
        let (gate, release) = AsyncStream<Void>.makeStream()
        let op = DeskOperation(kind: .create, machine: "work", state: .running)
        let store = store {
            $0.machinesClient.create = { _ in
                for await _ in gate { break }
                throw DeskError(.cancelled, "Cancelled")
            }
            $0.machinesClient.list = { [Machine(name: "default", status: .running), Machine(name: "work", status: .stopped)] }
            $0.operationsClient.cancel = { id in log.withValue { $0.append("cancel \(id == op.id)") }; release.yield() }
            $0.machinesClient.delete = { name, data in log.withValue { $0.append("delete \(name) \(data)") } }
        }
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.loaded(host: HostResources(cpuCount: 8, memoryBytes: 16 << 30, diskFreeBytes: 400 << 30), names: ["default"], config: nil))))
        await store.send(.sheet(.presented(.nameChanged("work"))))
        await store.send(.sheet(.presented(.saveTapped)))
        await store.send(.operationsUpdated([op]))
        await store.send(.sheet(.presented(.delegate(.stopCreating(name: "work")))))
        await store.receive(\.createFinished)
        #expect(store.state.sheet == nil)
        await store.receive(\.createCleanedUp)
        #expect(log.value == ["cancel true", "delete work true"])
        await store.skipReceivedActions(strict: false)
    }

    /// A failed create with the sheet open goes to the sheet, which learns whether Colima left a partly made machine; Try Again with
    /// deleteFirst deletes it, then creates (T5).
    @Test func CASE_MCH_35_failureAndTryAgain() async {
        let log = LockIsolated<[String]>([])
        let attempts = LockIsolated(0)
        let store = store {
            $0.machinesClient.create = { c in
                log.withValue { $0.append("create \(c.name)") }
                attempts.withValue { $0 += 1 }
                if attempts.value == 1 { throw DeskError(.commandFailed, "error starting vm: exit status 1") }
            }
            $0.machinesClient.delete = { name, data in log.withValue { $0.append("delete \(name) \(data)") } }
        }
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.nameChanged("work"))))
        await store.send(.sheet(.presented(.loaded(host: HostResources(cpuCount: 8, memoryBytes: 16 << 30, diskFreeBytes: 400 << 30), names: ["default"], config: nil))))
        await store.send(.sheet(.presented(.saveTapped)))
        await store.receive(\.createFinished)
        await store.receive(\.sheet)
        await store.send(.sheet(.presented(.delegate(.tryAgain(MachineConfig(name: "work"), deleteFirst: true)))))
        await store.receive(\.createFinished)
        #expect(log.value == ["create work", "delete work true", "create work"])
        #expect(store.state.toast == "work is ready")
        await store.skipReceivedActions(strict: false)
    }
}
