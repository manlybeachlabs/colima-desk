import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureShell

// T7: docker commands stay with the machine the person chose (docs/test-cases-docker-target.md).

/// A fake Docker context store with the stored choice, as the live client keeps them.
private final class ContextsFake: @unchecked Sendable {
    let lock = NSLock()
    var names: [String]
    var current: String?
    var chosen: String?
    var restored: [String] = []
    var remembered: [String?] = []
    var log: [String] = []
    var started: [String] = []
    init(_ names: [String], current: String?, chosen: String?) { self.names = names; self.current = current; self.chosen = chosen }
    func with<T>(_ body: (ContextsFake) -> T) -> T { lock.lock(); defer { lock.unlock() }; return body(self) }

    func install(_ d: inout DependencyValues, machines: [Machine]) {
        d.contextClient.dockerContexts = { self.with { f in f.names.map { DeskContext(name: $0, endpoint: "unix:///x/\($0)", isCurrent: $0 == f.current) } } }
        d.contextClient.chosenDocker = { self.with { $0.chosen } }
        d.contextClient.rememberDocker = { name in self.with { $0.chosen = name; $0.remembered.append(name) } }
        d.contextClient.restoreMachineContext = { machine in
            self.with { f in
                let name = DockerContextNaming.contextName(of: machine)
                f.restored.append(machine); if !f.names.contains(name) { f.names.append(name) }; f.current = name
            }
        }
        d.diagnosticsClient.appendLog = { text in self.with { $0.log.append(text) } }
        d.machinesClient.list = { machines }
        d.machinesClient.start = { name in self.with { $0.started.append(name) } }
        d.containersClient.list = { _ in [] }
        d.date = .constant(Date(timeIntervalSince1970: 1_000_000))
        d.continuousClock = TestClock()
    }
}

@MainActor
private func shellStore(_ machines: [Machine], selected: String, fake: ContextsFake) -> TestStoreOf<ShellFeature> {
    let storage = InMemoryStorage()
    let initial = withDependencies { $0.defaultInMemoryStorage = storage } operation: {
        var s = ShellFeature.State(machines: [], load: .loading)
        s.$selectedMachine.withLock { $0 = selected }
        s.$dockerTarget.withLock { $0 = nil }
        return s
    }
    let store = TestStore(initialState: initial) { ShellFeature() } withDependencies: {
        $0.defaultInMemoryStorage = storage
        fake.install(&$0, machines: machines)
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    return store
}

@MainActor
@Suite(.serialized)
struct DockerTargetShellTests {
    /// CASE-DTGT-12: at launch the chosen machine is stopped and its context is gone (`colima stop` while the app was closed): the app
    /// writes it back, current, logs it; the chip waits for the machine and offers Start, not Use.
    @Test func CASE_DTGT_12_launchRestoresTheContext() async {
        let fake = ContextsFake(["default", "orbstack"], current: "default", chosen: "colima")
        let store = shellStore([Machine(name: "default", status: .stopped)], selected: "default", fake: fake)
        await store.send(.onAppear)
        await store.receive(\.dockerTargetLoaded)
        await store.receive(\.machinesLoaded)
        await store.receive(\.dockerRestored)
        await store.receive(\.dockerTargetLoaded)
        #expect(fake.with { $0.restored } == ["default"])
        #expect(fake.with { $0.current } == "colima")
        #expect(fake.with { $0.remembered }.isEmpty)       // Colima's removal is not a choice: nothing replaced it
        #expect(store.state.dockerTarget?.contextName == "colima")
        #expect(store.state.dockerWaitingFor == "default")
        #expect(fake.with { $0.log }.contains { $0.hasSuffix("docker commands → default (context written back while default is stopped)\n") })
        await store.send(.startDockerMachineTapped)
        await store.finish()
        #expect(fake.with { $0.started } == ["default"])
    }

    /// CASE-DTGT-13: `docker context use colima-work` in Terminal while default runs is the person's new choice; the app follows it at its
    /// next read and never switches back; `docker context use orbstack` clears the choice (Colima Desk keeps only Colima machines).
    @Test func CASE_DTGT_13_outsideChangeReplacesTheChoice() async {
        let fake = ContextsFake(["default", "colima", "colima-work", "orbstack"], current: "colima-work", chosen: "colima")
        let machines = [Machine(name: "default", status: .running), Machine(name: "work", status: .running)]
        let store = shellStore(machines, selected: "default", fake: fake)
        await store.send(.onAppear)
        await store.receive(\.dockerTargetLoaded)
        await store.receive(\.machinesLoaded)
        await store.finish()
        #expect(fake.with { $0.remembered } == ["colima-work"])
        #expect(store.state.dockerTarget?.chosen == "colima-work")
        #expect(fake.with { $0.restored }.isEmpty)
        fake.with { $0.current = "orbstack" }
        await store.send(.refreshTick)
        await store.receive(\.dockerTargetLoaded)
        await store.receive(\.machinesLoaded)
        await store.finish()
        #expect(fake.with { $0.remembered } == ["colima-work", nil])
        #expect(store.state.dockerTarget?.words == "not Colima")
        #expect(fake.with { $0.log }.contains { $0.contains("docker commands → not Colima (changed outside Colima Desk, kept as the choice)") })
    }

    /// CASE-DTGT-14: while the chosen machine's stop runs (Colima removes its context in steps) nothing is decided; once it is stopped the
    /// context comes back and the choice is the same; the app's own stop of it says docker commands wait (no other app named).
    @Test func CASE_DTGT_14_stopKeepsTheChoice() async {
        let fake = ContextsFake(["default"], current: "default", chosen: "colima")
        let store = shellStore([Machine(name: "default", status: .stopping)], selected: "default", fake: fake)
        await store.send(.onAppear)
        await store.receive(\.dockerTargetLoaded)
        await store.receive(\.machinesLoaded)
        await store.finish()
        #expect(fake.with { $0.restored }.isEmpty && fake.with { $0.remembered }.isEmpty)
        let stop = DeskOperation(kind: .stop, machine: "default", state: .succeeded, started: Date(timeIntervalSince1970: 999_990))
        store.dependencies.machinesClient.list = { [Machine(name: "default", status: .stopped)] }
        await store.send(.operationsChanged([stop]))
        #expect(store.state.toast == "default stopped. docker commands wait for it.")
        await store.receive(\.machinesLoaded)
        await store.receive(\.dockerRestored)
        await store.skipReceivedActions()
        #expect(fake.with { $0.restored } == ["default"])
        #expect(fake.with { $0.chosen } == "colima")
        #expect(!(store.state.toast ?? "").contains("OrbStack"))
    }
}
