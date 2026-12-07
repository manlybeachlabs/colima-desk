import DeskBackend
import DeskKit
import Foundation
import Testing

@Suite struct OperationTests {
    @Test
    func CASE_BKD_10_startShowsProgressAndEndsRunning() async throws {
        let rig = Rig()
        try await rig.clients.machines.start("work")
        let operations = await rig.clients.operations.current()
        let start = try #require(operations.first)
        #expect(start.kind == .start && start.machine == "work" && start.state == .succeeded)
        // Colima's lines, read: tidy words with the step's subject (ux-r1-create-03).
        #expect(start.progress == ["Starting colima", "Runtime: docker", "Starting the machine…", "Provisioning docker…", "Starting docker…", "Done"])
        #expect(await rig.backend.store.state[machine: "work"]?.machine.status == .running)
    }

    /// The download amount measured from Colima's cache moves the download step and its bar (no terminal: no bar line); a file growing
    /// after a later step has finished is not the download; Colima's `done` finishes every step before the command ends (items 2, 5).
    @Test
    func CASE_BKD_25_downloadBytesAndTheDoneEdge() async throws {
        let queue = DeskOperationQueue()
        let id = UUID()
        let seen = AsyncStream<[DeskOperation]>.makeStream()
        try await queue.run(.create, machine: "default", id: id) { report in
            report.plan(.plan(.create, activate: true))
            report.colima(#"time="t" level=info msg="creating and starting ..." context=vm"#)
            report.colima(#"time="t" level=info msg="downloading disk image ..." context=vm"#)
            report.downloaded(120_000_000)
            try await Task.sleep(for: .milliseconds(50))
            let mid = await queue.current.first { $0.id == id }
            seen.continuation.yield(mid.map { [$0] } ?? [])
            report.unpacking()   // the file stopped growing at its size: Colima unpacks it
            try await Task.sleep(for: .milliseconds(50))
            let unpacking = await queue.current.first { $0.id == id }
            seen.continuation.yield(unpacking.map { [$0] } ?? [])
            report.colima(#"time="t" level=info msg="Starting the instance `colima` with internal VM driver `vz`""#)
            report.downloaded(332_354_401)   // a late read once the machine step runs: not the download any more
            report.colima(#"time="t" level=info msg="provisioning ..." context=docker"#)
            report.downloaded(200_000_000)   // decompressing after the download: not the download
            report.colima(#"time="t" level=info msg=done"#)
            try await Task.sleep(for: .milliseconds(50))
            let done = await queue.current.first { $0.id == id }
            seen.continuation.yield(done.map { [$0] } ?? [])
            seen.continuation.finish()
        }
        var snaps: [DeskOperation] = []
        for await list in seen.stream { snaps += list }
        let mid = try #require(snaps.first)
        #expect(mid.downloadedBytes == 120_000_000)
        #expect(mid.steps.first { $0.status == .running }?.step == .download)
        #expect(abs((mid.fraction ?? 0) - 120_000_000 / 332_354_401.0) < 0.001)
        #expect(snaps.count == 3 && snaps[1].unpacking && snaps[1].fraction == nil, "unpacking: no bar")
        let done = try #require(snaps.last)
        #expect(done.downloadedBytes == 120_000_000)
        #expect(done.state == .running && done.stepsDone, "every step done at Colima's done, before the command ends")
    }

    /// Turning Kubernetes on: Colima's k3s lines move the "Download Kubernetes" step (never the Linux image), the bytes growing in the cache
    /// are its amount only while it runs, the edit says why it restarts (T3, owner 2, 2.1).
    @Test
    func CASE_BKD_26_kubernetesTurnOnStepsAndAmount() async throws {
        let queue = DeskOperationQueue()
        let id = UUID()
        let seen = AsyncStream<DeskOperation>.makeStream()
        try await queue.run(.edit, machine: "default", id: id) { report in
            report.plan(.plan(.edit, kubernetes: true, turningKubernetesOn: true))
            report.purpose(.kubernetesOn)
            // The stop that comes first: its lines start no step and its `done` ends nothing.
            report.colima(#"time="t" level=info msg="stopping ..." context=docker"#)
            report.colima(#"time="t" level=info msg="stopping ..." context=vm"#)
            report.colima(#"time="t" level=info msg=done"#)
            try await Task.sleep(for: .milliseconds(50))
            if let stopped = await queue.current.first(where: { $0.id == id }) { seen.continuation.yield(stopped) }
            report.downloaded(5_000_000)   // a file growing before the step: not counted
            report.colima(#"time="t" level=info msg="starting ..." context=vm"#)
            report.colima(#"time="t" level=info msg="provisioning ..." context=docker"#)
            report.colima(#"time="t" level=info msg="provisioning ..." context=kubernetes"#)
            report.colima(#"time="t" level=info msg="downloading and installing ..." context=kubernetes"#)
            report.downloaded(42_000_000)
            try await Task.sleep(for: .milliseconds(50))
            if let mid = await queue.current.first(where: { $0.id == id }) { seen.continuation.yield(mid) }
            report.colima(#"time="t" level=info msg="starting ..." context=kubernetes"#)
            report.downloaded(240_000_000)   // late: Kubernetes is starting
            try await Task.sleep(for: .milliseconds(50))
            if let late = await queue.current.first(where: { $0.id == id }) { seen.continuation.yield(late) }
            seen.continuation.finish()
        }
        var snaps: [DeskOperation] = []
        for await op in seen.stream { snaps.append(op) }
        let stopped = try #require(snaps.first)
        #expect(stopped.steps.allSatisfy { $0.status == .waiting } && !stopped.stepsDone)
        let mid = try #require(snaps.dropFirst().first)
        #expect(mid.purpose == .kubernetesOn)
        #expect(mid.steps.map(\.step) == [.vm, .docker, .kubernetesDownload, .kubernetes])
        #expect(mid.steps.first { $0.status == .running }?.step == .kubernetesDownload)
        #expect(!mid.steps.contains { $0.step == .download })
        #expect(mid.downloadedBytes == 42_000_000)
        #expect(OperationProgress(mid, now: mid.started).currentWords == "Downloading Kubernetes · 42 of about 240 MB")
        let late = try #require(snaps.last)
        #expect(late.steps.first { $0.status == .running }?.step == .kubernetes)
        #expect(late.downloadedBytes == nil && late.fraction == nil)
    }

    /// A download bar that redraws replaces its line and moves the fraction (ux-r1-create-04, -12).
    @Test
    func CASE_BKD_10_downloadBarReplacesItsLine() async throws {
        let queue = DeskOperationQueue()
        let id = UUID()
        try await queue.run(.create, machine: "work", id: id) { report in
            report.plan(.plan(.create, activate: true))
            for line in ["INFO[0000] downloading disk image ...  context=vm", "  10.0% 30 MiB", "  20.0% 60 MiB", "  42.0% 126 MiB"] { report.colima(line) }
            report.colima("INFO[0040] starting ...  context=docker")
            report.colima("time=\"t\" level=fatal msg=\"boom\"")
        }
        let op = try #require(await queue.current.first)
        #expect(op.progress == ["Downloading disk image…", "42.0% 126 MiB", "Starting docker…"])
        #expect(op.fraction == 1)
        #expect(op.steps.map(\.step) == [.download, .vm, .docker, .dockerCommands] && op.steps.allSatisfy { $0.status == .done })
    }

    /// Each step line starts its step; a failure fails the running one (T4, T5).
    @Test
    func CASE_BKD_10_stepsFollowColimaLines() async throws {
        let queue = DeskOperationQueue()
        let (gate, open) = AsyncStream<Void>.makeStream()
        let run = Task {
            try await queue.run(.create, machine: "work") { report in
                report.plan(.plan(.create))
                report.colima("INFO[0001] creating and starting ...  context=vm")
                for await _ in gate { break }
                throw DeskError(.commandFailed, "error starting vm")
            }
        }
        #expect(await eventually { await queue.current.first?.steps.first { $0.status == .running }?.step == .vm })
        let running = try #require(await queue.current.first)
        #expect(running.steps.map(\.status) == [.done, .running, .waiting])
        open.yield()
        _ = try? await run.value
        let failed = try #require(await queue.current.first)
        #expect(OperationProgress(failed, now: Date()).failedStep == .vm)
    }

    @Test
    func CASE_BKD_10_busyStatusWhileStarting() async throws {
        let rig = Rig()
        await rig.colima.hold("start:work")
        let start = Task { try await rig.clients.machines.start("work") }
        #expect(await eventually { await rig.backend.store.state[machine: "work"]?.machine.status == .starting })
        // A poll in the middle keeps showing the busy status.
        try await rig.backend.refreshMachines()
        #expect(await rig.backend.store.state[machine: "work"]?.machine.status == .starting)
        #expect(await eventually { await rig.clients.operations.current().first?.progress.count == 2 })
        await rig.colima.release("start:work")
        try await start.value
        #expect(await rig.backend.store.state[machine: "work"]?.machine.status == .running)
    }

    @Test
    func CASE_BKD_11_oneOperationPerMachine() async throws {
        let rig = Rig()
        await rig.colima.hold("start:work")
        let start = Task { try await rig.clients.machines.start("work") }
        #expect(await eventually { await rig.colima.count("start:work") == 1 })
        let delete = Task { try await rig.clients.machines.delete("work", true) }
        #expect(await eventually { await rig.clients.operations.current().count == 2 })
        try await Task.sleep(for: .milliseconds(50))
        let states = await rig.clients.operations.current().map(\.state)
        #expect(states == [.running, .queued])
        #expect(await rig.colima.count("delete") == 0)
        await rig.colima.release("start:work")
        try await start.value
        try await delete.value
        #expect(await rig.colima.calls.filter { !$0.hasPrefix("list") && !$0.hasPrefix("status") } == ["start:work", "delete:work:data"])
        #expect(await rig.backend.store.state[machine: "work"] == nil)
    }

    @Test
    func CASE_BKD_12_machinesRunSideBySide() async throws {
        let rig = Rig()
        await rig.colima.hold("stop:default")
        let stop = Task { try await rig.clients.machines.stop("default") }
        #expect(await eventually { await rig.colima.count("stop:default") == 1 })
        try await rig.clients.machines.start("work")
        #expect(await rig.backend.store.state[machine: "work"]?.machine.status == .running)
        await rig.colima.release("stop:default")
        try await stop.value
    }

    @Test
    func CASE_BKD_13_cancelQueuedNeverRuns() async throws {
        let rig = Rig()
        await rig.colima.hold("start:work")
        let start = Task { try await rig.clients.machines.start("work") }
        #expect(await eventually { await rig.colima.count("start:work") == 1 })
        let delete = Task { try await rig.clients.machines.delete("work", false) }
        #expect(await eventually { await rig.clients.operations.current().count == 2 })
        let queued = try #require(await rig.clients.operations.current().last)
        try await rig.clients.operations.cancel(queued.id)
        await #expect(throws: DeskError.cancelled) { try await delete.value }
        #expect(await rig.clients.operations.current().last?.state == .cancelled)
        await rig.colima.release("start:work")
        try await start.value
        #expect(await rig.colima.count("delete") == 0)
    }

    @Test
    func CASE_BKD_14_cancelRunning() async throws {
        let rig = Rig()
        await rig.colima.hold("start:work")
        let start = Task { try await rig.clients.machines.start("work") }
        #expect(await eventually { await rig.colima.count("start:work") == 1 })
        let running = try #require(await rig.clients.operations.current().first)
        try await rig.clients.operations.cancel(running.id)
        do {
            try await start.value
            Issue.record("start did not throw")
        } catch {
            #expect((error as? DeskError)?.message == "Cancelled")
        }
        #expect(await rig.clients.operations.current().first?.state == .cancelled)
        // The machine is free again.
        await rig.colima.release("start:work")
        try await rig.clients.machines.start("work")
    }

    @Test
    func CASE_BKD_15_failedOperationKeepsError() async throws {
        let rig = Rig()
        await rig.colima.fail("start:work", with: FakeFailure(message: "disk is full"))
        do {
            try await rig.clients.machines.start("work")
            Issue.record("start did not throw")
        } catch {
            #expect((error as? DeskError)?.message == "disk is full")
        }
        let failed = try #require(await rig.clients.operations.current().first)
        #expect(failed.state == .failed)
        #expect(failed.error?.message == "disk is full")
        #expect(await rig.backend.store.state[machine: "work"]?.machine.status == .stopped)
    }

    @Test
    func CASE_BKD_15_refusedOperationSaysWhy() async throws {
        let rig = Rig()
        await #expect(throws: DeskError(.invalidInput, "Machine default is already running")) {
            try await rig.clients.machines.start("default")
        }
        #expect(await rig.colima.count("start") == 0)
    }

    @Test
    func CASE_BKD_16_pullStreamsProgress() async throws {
        let rig = Rig()
        var statuses: [String] = []
        for try await progress in rig.clients.images.pull("default", "nginx:latest") { statuses.append(progress.status) }
        #expect(statuses.first == "Pulling from library/nginx")
        #expect(statuses.count == 4)
        let pull = try #require(await rig.clients.operations.current().first)
        #expect(pull.kind == .pull && pull.subject == "nginx:latest" && pull.state == .succeeded && pull.fraction == 1)
        #expect(pull.progress.contains("abc123: Downloading"))
        #expect(await rig.backend.store.state[machine: "default"]?.images.contains { $0.tags == ["nginx:latest"] } == true)
    }

    @Test
    func CASE_BKD_16_updatesStreamFollowsAnOperation() async throws {
        let rig = Rig()
        let seen = Task {
            var states: [DeskOperation.State] = []
            for await list in rig.clients.operations.updates() {
                if let state = list.first?.state, states.last != state { states.append(state) }
                if list.first?.state.isFinished == true { break }
            }
            return states
        }
        try await Task.sleep(for: .milliseconds(20))
        try await rig.clients.machines.start("work")
        let states = await seen.value
        #expect(states.first == .queued || states.first == .running)
        #expect(states.last == .succeeded)
    }
}
