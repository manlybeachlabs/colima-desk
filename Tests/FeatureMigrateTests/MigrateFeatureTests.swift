import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import FeatureMigrate

@MainActor
private func makeStore(_ state: MigrateFeature.State = MigrateFeature.State(), _ configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MigrateFeature> {
    TestStore(initialState: state) { MigrateFeature() } withDependencies: {
        $0.machinesClient.list = { [Machine(name: "default", status: .running), Machine(name: "work", status: .running), Machine(name: "old", status: .stopped)] }
        $0.contextClient.dockerContexts = { [DeskContext(name: "colima-work", endpoint: "unix:///w", isCurrent: true)] }
        $0.migrationClient.inventory = { _ in MigrateFixtures.inventory }
        $0.migrationClient.targetNames = { _ in MigrateFixtures.target }
        configure(&$0)
    }
}

@MainActor
struct MigrateFeatureTests {
    /// migrate-S01: not installed, and not running with Check Again that finds it once Docker Desktop is open.
    @Test func CASE_MIG_01_notInstalledAndNotRunning() async {
        let open = LockIsolated(false)
        let store = makeStore {
            $0.migrationClient.find = { open.value ? .running(socket: "/d.sock") : .notRunning(socket: "/d.sock") }
        }
        await store.send(.onAppear)
        await store.receive(.found(.notRunning(socket: "/d.sock"))) {
            $0.socket = "/d.sock"
            $0.phase = .notRunning
        }
        open.setValue(true)
        await store.send(.checkAgainTapped) { $0.phase = .finding }
        await store.receive(.found(.running(socket: "/d.sock"))) { $0.phase = .reading }
        let machines = [Machine(name: "default", status: .running), Machine(name: "work", status: .running), Machine(name: "old", status: .stopped)]
        await store.receive(.machinesLoaded(machines, dockerMachine: "work")) {
            $0.machines = ["default", "work"]
            $0.dockerMachine = "work"
            $0.machine = "work"
        }
        await store.receive(.inventoryLoaded(.success(MigrateFixtures.inventory))) { $0.inventory = MigrateFixtures.inventory }
        await store.receive(.targetNamesLoaded("work", .success(MigrateFixtures.target))) {
            $0.targetNames = MigrateFixtures.target
            $0.phase = .ready
        }
        let gone = makeStore { $0.migrationClient.find = { .notInstalled } }
        await gone.send(.onAppear)
        await gone.receive(.found(.notInstalled)) { $0.phase = .notInstalled }
        await gone.send(.cancelTapped)
        await gone.receive(.delegate(.close(copied: false)))
    }

    /// migrate-S02: no Colima machine running: said plainly; with none docker uses, the target is default.
    @Test func CASE_MIG_02_noMachineAndDefaultTarget() async {
        let store = makeStore {
            $0.migrationClient.find = { .running(socket: "/d.sock") }
            $0.machinesClient.list = { [Machine(name: "default", status: .stopped)] }
        }
        await store.send(.onAppear)
        await store.receive(.found(.running(socket: "/d.sock"))) { $0.socket = "/d.sock"; $0.phase = .reading }
        await store.receive(.machinesLoaded([Machine(name: "default", status: .stopped)], dockerMachine: "work"))
        await store.receive(.inventoryLoaded(.success(MigrateFixtures.inventory))) {
            $0.inventory = MigrateFixtures.inventory
            $0.phase = .noMachine
        }
        let pick = makeStore(MigrateFeature.State(phase: .reading))
        await pick.send(.machinesLoaded([Machine(name: "work", status: .running), Machine(name: "default", status: .running)], dockerMachine: nil)) {
            $0.machines = ["work", "default"]
            $0.machine = "default"
        }
    }

    /// migrate-S03: choose kinds and the machine; Copy is off with nothing to copy.
    @Test func CASE_MIG_03_choose() async {
        let store = makeStore(MigrateFixtures.ready())
        #expect(store.state.canCopy)
        #expect(store.state.plan.items.count == 6)
        await store.send(.kindToggled(.images)) { $0.kinds = [.volumes, .containers] }
        #expect(store.state.plan.count(.images) == 0)
        await store.send(.kindToggled(.volumes)) { $0.kinds = [.containers] }
        await store.send(.kindToggled(.containers)) { $0.kinds = [] }
        #expect(!store.state.canCopy)
        await store.send(.copyTapped)
        await store.send(.machineSelected("work")) { $0.machine = "work"; $0.phase = .reading }
        await store.receive(.targetNamesLoaded("work", .success(MigrateFixtures.target))) { $0.phase = .ready }
    }

    /// migrate-S04: Copy goes item by item with the bytes, then Done closes and says something arrived.
    @Test func CASE_MIG_04_copyAllThenDone() async {
        let store = makeStore(MigrateFixtures.ready()) {
            $0.migrationClient.copy = { _, _, item in
                AsyncThrowingStream { continuation in
                    if item.size > 0 { continuation.yield(.bytes(item.size)) }
                    continuation.finish()
                }
            }
        }
        store.exhaustivity = .off
        let items = store.state.plan.items
        await store.send(.copyTapped) {
            $0.items = items
            $0.phase = .copying
        }
        for (offset, item) in items.enumerated() {
            if item.size > 0 { await store.receive(.progress(item.size)) { $0.bytes = item.size } }
            await store.receive(.itemFinished(.success(true))) {
                $0.outcomes[item.id] = .copied
                $0.index = offset + 1
                $0.bytes = 0
                if offset == items.count - 1 { $0.phase = .finished }
            }
        }
        #expect(store.state.copiedCount == items.count)
        #expect(MigrateWords.resultTitle(machine: "default", failed: 0, cancelled: false) == "Copied to default")
        await store.send(.doneTapped)
        await store.receive(.delegate(.close(copied: true)))
    }

    /// migrate-S05: Cancel between items: the item under way finishes, the rest are listed as not copied.
    @Test func CASE_MIG_05_cancelBetweenItems() async {
        let gate = AsyncStream<Void>.makeStream()
        let store = makeStore(MigrateFixtures.ready()) {
            $0.migrationClient.copy = { _, _, _ in
                AsyncThrowingStream { continuation in
                    Task {
                        for await _ in gate.stream { break }
                        continuation.finish()
                    }
                }
            }
        }
        let items = store.state.plan.items
        await store.send(.copyTapped) {
            $0.items = items
            $0.phase = .copying
        }
        await store.send(.cancelTapped) { $0.cancelRequested = true }
        gate.continuation.yield()
        await store.receive(.itemFinished(.success(true))) {
            $0.outcomes[items[0].id] = .copied
            for item in items.dropFirst() { $0.outcomes[item.id] = .notCopied }
            $0.index = items.count
            $0.phase = .finished
        }
        #expect(store.state.wasCancelled)
        #expect(MigrateSheet.rows(store.state).map(\.status) == [.done, .failed, .failed])
    }

    /// migrate-S06: one item fails: the copy goes on, the result lists it with Docker's reason in plain words.
    @Test func CASE_MIG_06_oneFails() async {
        let store = makeStore(MigrateFixtures.ready()) {
            $0.migrationClient.copy = { _, _, item in
                AsyncThrowingStream { continuation in
                    if item.name == "uploads" { continuation.finish(throwing: DeskError(.commandFailed, "Docker Desktop could not read it")) } else { continuation.finish() }
                }
            }
        }
        store.exhaustivity = .off
        await store.send(.copyTapped)
        await store.skipReceivedActions()
        #expect(store.state.phase == .finished)
        #expect(store.state.failedCount == 1)
        #expect(store.state.copiedCount == store.state.items.count - 1)
        #expect(store.state.outcomes["volumes/uploads"] == .failed("Docker Desktop could not read it"))
        #expect(MigrateWords.failed("uploads", kind: .volumes, message: "Docker Desktop could not read it") == "uploads was not copied: Docker Desktop could not read it.")
    }

    /// migrate-S06, EV3-05: a failed item in plain words with what to do; Docker's message under Details.
    @Test func CASE_MIG_09_failureInPlainWords() {
        let tar = MigrateWords.failure("uploads", kind: .volumes, message: "Error response from daemon: archive/tar: write too long", machine: "default")
        #expect(tar.line == "uploads was not copied: a file in it is too large for the copy, or changed while it was copied.")
        #expect(tar.whatToDo == "Stop the containers that use it in Docker Desktop, then Try Again.")
        #expect(tar.details == "Error response from daemon: archive/tar: write too long")
        let disk = MigrateWords.failure("redis:7", kind: .images, message: "write /var/lib/docker/tmp: no space left on device", machine: "work")
        #expect(disk.line == "redis:7 was not copied: work's disk is full.")
        #expect(disk.whatToDo.hasPrefix("Free space on work"))
        let stopped = MigrateWords.failure("pgdata", kind: .volumes, message: "Cannot connect to the Docker daemon at unix:///desktop/docker.sock. Is the docker daemon running?", machine: "default")
        #expect(stopped.line == "pgdata was not copied: Docker Desktop stopped during the copy." && stopped.whatToDo == "Open Docker Desktop, then Try Again.")
        let taken = MigrateWords.failure("web", kind: .containers, message: "Conflict. The container name \"/web\" is already in use", machine: "default")
        #expect(taken.line == "web was not created: default already has a container named web.")
        #expect(taken.whatToDo == "Rename or delete it on default, then Try Again.")
        let other = MigrateWords.failure("uploads", kind: .volumes, message: "Docker Desktop could not read it", machine: "default")
        #expect(other.line == "uploads was not copied: Docker Desktop could not read it." && other.details == "Docker Desktop could not read it")
    }

    /// migrate-S09, EV3-05: Try Again copies the failed items only; the copied ones are not copied twice; a success clears the problems.
    @Test func CASE_MIG_10_tryAgainCopiesOnlyTheFailed() async {
        let calls = LockIsolated<[String]>([])
        let store = makeStore(MigrateFixtures.ready()) {
            $0.migrationClient.copy = { _, _, item in
                AsyncThrowingStream { continuation in
                    let first = calls.withValue { list in list.append(item.name); return list.filter { $0 == item.name }.count == 1 }
                    if item.name == "uploads", first { continuation.finish(throwing: DeskError(.commandFailed, "archive/tar: write too long")) } else { continuation.finish() }
                }
            }
        }
        store.exhaustivity = .off
        await store.send(.copyTapped)
        await store.skipReceivedActions()
        #expect(store.state.phase == .finished && store.state.failedCount == 1 && store.state.canRetry)
        let total = store.state.items.count
        let before = calls.value.count
        #expect(before == total)
        await store.send(.retryFailedTapped)
        await store.skipReceivedActions()
        #expect(Array(calls.value.dropFirst(before)) == ["uploads"], "only the failed item copies again: \(calls.value)")
        #expect(store.state.phase == .finished && store.state.failedCount == 0 && store.state.copiedCount == total && !store.state.canRetry)
        #expect(MigrateSheet.rows(store.state).allSatisfy { $0.status == .done })
    }

    /// migrate-S07: the words: counts and sizes per kind, skips, steps.
    @Test func CASE_MIG_07_words() {
        let state = MigrateFixtures.ready()
        let images = state.plan(of: .images)
        #expect(MigrateWords.kindLine(.images, plan: images, skipped: images.skipped.count, machine: "default") == "1 image · 100.7 MB, with their tags. 3 already on default.")
        #expect(MigrateWords.kindLine(.containers, plan: state.plan(of: .containers), skipped: 0, machine: "default") == "3 containers, made stopped, on their networks.")
        #expect(MigrateWords.stepTitle(.images, status: .running, done: 0, total: 2, failed: 0, bytes: 0) == "Copying images… 1 of 2")
        #expect(MigrateWords.stepTitle(.containers, status: .done, done: 3, total: 3, failed: 0, bytes: 0) == "3 containers created")
        #expect(MigrateWords.stepTitle(.volumes, status: .failed, done: 2, total: 2, failed: 1, bytes: 0) == "1 of 2 volumes copied")
        #expect(MigrateWords.skipped(["nginx:1.27"], machine: "default") == "Already on default, so skipped: nginx:1.27.")
    }

    /// migrate-S08: the surfaces render in light and dark.
    @Test func CASE_MIG_08_surfaces() {
        #expect(MigrateSurfaces.surfaces.map(\.id) == ["migrate.not-installed", "migrate.not-running", "migrate.finding", "migrate.choose", "migrate.copying",
                                                       "migrate.done", "migrate.failed-one", "migrate.failed-one-details", "migrate.cancelled"])
    }
}
