import ComposableArchitecture
import DeskKit
import Foundation
import Testing

private let t0 = Date(timeIntervalSince1970: 1_000_000)

@Suite struct EngineStateTests {
    @Test func unknownBeforeTheFirstRead() {
        #expect(EngineState.derive(machines: nil, selected: nil, operations: [], now: t0) == .unknown)
        #expect(EngineState.derive(machines: nil, selected: "default", operations: [], now: t0) == .unknown)
    }

    @Test func notInstalled() {
        let error = DeskError(.colimaNotInstalled, "no colima")
        #expect(EngineState.derive(machines: nil, loadError: error, selected: nil, operations: [], now: t0) == .noColima)
        // Another failure is said (live finding: pages drew nothing while it stayed unknown).
        #expect(EngineState.derive(machines: nil, loadError: DeskError(.unknown, "x"), selected: nil, operations: [], now: t0) == .unavailable(DeskError(.unknown, "x")))
    }

    @Test func noMachine() {
        #expect(EngineState.derive(machines: [], selected: nil, operations: [], now: t0) == .noMachine)
    }

    @Test func runningAndStopped() {
        let machines = [Machine(name: "default", status: .stopped), Machine(name: "work", status: .running)]
        #expect(EngineState.derive(machines: machines, selected: "work", operations: [], now: t0) == .running(machine: "work"))
        #expect(EngineState.derive(machines: machines, selected: "default", operations: [], now: t0) == .stopped(machine: "default", otherRunning: "work"))
        let alone = [Machine(name: "default", status: .stopped)]
        #expect(EngineState.derive(machines: alone, selected: "default", operations: [], now: t0) == .stopped(machine: "default", otherRunning: nil))
    }

    @Test func startingFromAnOperation() {
        let machines = [Machine(name: "default", status: .stopped)]
        let op = DeskOperation(kind: .start, machine: "default", progress: ["starting docker"], state: .running, started: t0,
                               steps: [OperationStep(step: .vm, status: .done), OperationStep(step: .docker, status: .running)])
        let state = EngineState.derive(machines: machines, selected: "default", operations: [op], now: t0.addingTimeInterval(42))
        guard case let .starting(machine, progress) = state else { Issue.record("not starting: \(state)"); return }
        #expect(machine == "default")
        #expect(progress.title == "Starting default")
        #expect(progress.current?.step == .docker)
        #expect(progress.line == "Starting Docker… 0:42")
        #expect(progress.footer == "step 2 of 2 · 0:42")
        #expect(progress.lastLine == "starting docker")
    }

    @Test func firstMachineCreatingBeforeColimaListsIt() {
        let op = DeskOperation(kind: .create, machine: "default", state: .running, started: t0)
        let state = EngineState.derive(machines: [], selected: nil, operations: [op], now: t0)
        #expect(state == .creating(machine: "default", progress: OperationProgress(op, now: t0)))
    }

    @Test func createOfAnotherMachineLeavesThePickedOne() {
        let machines = [Machine(name: "default", status: .running)]
        let op = DeskOperation(kind: .create, machine: "work", state: .running, started: t0)
        #expect(EngineState.derive(machines: machines, selected: "default", operations: [op], now: t0) == .running(machine: "default"))
    }

    @Test func startFailed() {
        let machines = [Machine(name: "default", status: .stopped)]
        let op = DeskOperation(kind: .start, machine: "default", state: .failed, error: DeskError(.commandFailed, "vz error"), started: t0,
                               steps: [OperationStep(step: .vm, status: .failed)])
        let state = EngineState.derive(machines: machines, selected: "default", operations: [op], now: t0)
        guard case let .startFailed(machine, progress) = state else { Issue.record("not failed: \(state)"); return }
        #expect(machine == "default")
        #expect(progress.failedStep == .vm)
        #expect(progress.error?.message == "vz error")
        // A failed start followed by a stop that worked: stopped again.
        let stop = DeskOperation(kind: .stop, machine: "default", state: .succeeded, started: t0)
        #expect(EngineState.derive(machines: machines, selected: "default", operations: [op, stop], now: t0) == .stopped(machine: "default", otherRunning: nil))
    }
}

@Suite struct OperationProgressTests {
    @Test func elapsedWords() {
        #expect(ElapsedText.format(7) == "0:07")
        #expect(ElapsedText.format(72) == "1:12")
        #expect(ElapsedText.format(3725) == "1:02:05")
        #expect(ElapsedText.format(-3) == "0:00")
    }

    @Test func stepWords() {
        #expect(MachineStep.allCases.map(\.title) == ["Download Linux image", "Start the machine", "Start Docker", "Download Kubernetes", "Start Kubernetes", "Set up docker commands"])
        #expect(MachineStep.dockerCommands.doneTitle(machine: "default") == "docker commands use default")
        #expect(MachineStep.allCases.allSatisfy { $0.runningTitle.hasSuffix("…") })
    }

    @Test func titles() {
        #expect(OperationProgress.title(.create, machine: "default") == "Creating default")
        #expect(OperationProgress.title(.edit, machine: "work") == "Applying changes to work")
        let op = DeskOperation(kind: .create, machine: "work", state: .running, started: t0)
        #expect(OperationProgress(op, now: t0.addingTimeInterval(5)).line == "Creating… 0:05")
    }

    @Test func oldOperationsDecodeWithoutSteps() throws {
        let op = DeskOperation(kind: .start, machine: "default", state: .running, started: t0)
        var json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(op)) as! [String: Any]
        json.removeValue(forKey: "steps")
        let decoded = try JSONDecoder().decode(DeskOperation.self, from: JSONSerialization.data(withJSONObject: json))
        #expect(decoded == op)
    }
}

@Suite struct DockerTargetWordsTests {
    @Test func theMappings() {
        #expect(DockerTargetWords.words(context: "colima") == "default")
        #expect(DockerTargetWords.words(context: "colima-work") == "work")
        #expect(DockerTargetWords.words(context: "desktop-linux") == "Docker Desktop")
        #expect(DockerTargetWords.words(context: "orbstack") == "OrbStack")
        #expect(DockerTargetWords.words(context: "default") == "another Docker app (not Colima)")
        #expect(DockerTargetWords.words(context: "remote-box") == "remote-box")
    }

    @Test func target() {
        let target = DockerTarget(contextName: "colima-work")
        #expect(target.machine == "work")
        #expect(target.uses("work"))
        #expect(target.isColima)
        #expect(DockerTarget(contextName: "desktop-linux").machine == nil)
    }
}

@Suite struct ResourcePhaseTests {
    @Test func backgroundReloadKeepsWhatIsShown() {
        var phase = ResourcePhase<[String]>.loaded(["a"])
        do { let shows = phase.beginLoad(trigger: .background); #expect(shows == false) }
        do { let shows = phase.beginLoad(trigger: .appear); #expect(shows == false) }
        #expect(phase == .loaded(["a"]))
    }

    @Test func noMachineBackgroundReloadStaysQuiet() {
        // Engine off: nothing shown, an events reload and an appear never show Loading, Docker unreachable is not an error.
        var phase = ResourcePhase<[String]>.idle
        do { let shows = phase.beginLoad(trigger: .background); #expect(shows == false) }
        var since: Date?
        phase.apply(.failure(DeskError(.dockerUnreachable, "no socket")), engine: .noMachine, now: t0, unreachableSince: &since)
        #expect(phase == .idle)
        phase.apply(.failure(DeskError(.dockerUnreachable, "no socket")), engine: .stopped(machine: "default", otherRunning: nil))
        #expect(phase == .idle)
    }

    @Test func loadingOnlyAfterTheDelayOnAMachineChange() {
        var phase = ResourcePhase<[String]>.loaded(["a"])
        do { let shows = phase.beginLoad(trigger: .machineChanged); #expect(shows == true) }
        #expect(phase == .idle)                      // not Loading at once
        phase.apply(.success(["b"]), engine: .running(machine: "work"))
        phase.showLoadingIfStillIdle()               // the delayed Loading comes after the answer: nothing
        #expect(phase == .loaded(["b"]))
        var slow = ResourcePhase<[String]>.idle
        do { let shows = slow.beginLoad(trigger: .machineChanged); #expect(shows) }
        slow.showLoadingIfStillIdle()
        #expect(slow == .loading)
        #expect(ResourcePhase<[String]>.showLoadingAfter == .milliseconds(300))
    }

    @Test func unreachableWithinTenSecondsOfAStopKeepsWhatIsShown() {
        var phase = ResourcePhase<[String]>.loaded(["a"])
        var since: Date?
        let unreachable = DeskError(.dockerUnreachable, "no socket")
        phase.apply(.failure(unreachable), engine: .running(machine: "default"), now: t0, unreachableSince: &since)
        #expect(phase == .loaded(["a"]))
        phase.apply(.failure(unreachable), engine: .running(machine: "default"), now: t0.addingTimeInterval(9), unreachableSince: &since)
        #expect(phase == .loaded(["a"]))
        phase.apply(.failure(unreachable), engine: .running(machine: "default"), now: t0.addingTimeInterval(10), unreachableSince: &since)
        #expect(phase == .failed(unreachable))
        phase.apply(.success(["b"]), engine: .running(machine: "default"), now: t0.addingTimeInterval(11), unreachableSince: &since)
        #expect(since == nil)
    }

    @Test func otherErrorsShow() {
        var phase = ResourcePhase<[String]>.loaded(["a"])
        phase.apply(.failure(DeskError(.commandFailed, "boom")), engine: .running(machine: "default"))
        #expect(phase == .failed(DeskError(.commandFailed, "boom")))
    }
}

@Suite struct MachineConfigTests {
    @Test func recommended() {
        let big = MachineConfig.recommended(hostMemoryBytes: 16 << 30)
        #expect(big.memoryGiB == 4)
        #expect(big.name == "default")
        #expect(big.cpus == 2 && big.diskGiB == 100 && big.vmType == .vz && big.mountType == .virtiofs && big.runtime == .docker)
        #expect(big.activate)
        #expect(MachineConfig.recommended(hostMemoryBytes: 8 << 30).memoryGiB == 2)
        #expect(DefaultMachine.caption(hostMemoryBytes: 32 << 30) == "2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes")
        #expect(DefaultMachine.caption(hostMemoryBytes: 32 << 30, engine: .eligible)
                == "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit)\nabout 300 MB to download, 1 to 5 minutes")
        let krunkit = MachineConfig.recommended(hostMemoryBytes: 16 << 30, engine: .eligible)
        #expect(krunkit.vmType == .krunkit && !krunkit.vzRosetta && krunkit.mountType == .sshfs)
        let vz = MachineConfig.recommended(hostMemoryBytes: 16 << 30, engine: .krunkitMissing)
        #expect(vz.vmType == .vz && vz.vzRosetta)
        #expect(DefaultMachine.caption(hostMemoryBytes: 8 << 30).hasPrefix("2 CPUs · 2 GB memory"))
    }

    @Test func createDefaultMachineActivates() async throws {
        let created = LockedBox<MachineConfig?>(nil)
        var machines = MachinesClient()
        machines.create = { config in created.set(config) }
        var host = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in })
        host.memoryBytes = { 8 << 30 }
        try await createDefaultMachine(machines: machines, host: host)
        #expect(created.get() == .recommended(hostMemoryBytes: 8 << 30, activate: true))
    }

    /// EV2-05: a Docker page's one-click create uses the engine chosen on the page ("Use Apple Virtualization instead"), as the Machines page.
    @Test func createDefaultMachineUsesTheChosenEngine() async throws {
        let created = LockedBox<MachineConfig?>(nil)
        var machines = MachinesClient()
        machines.create = { config in created.set(config) }
        var host = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in })
        host.memoryBytes = { 16 << 30 }
        try await withDependencies {
            $0.engineClient = EngineClient(capability: { _ in .eligible }, installKrunkit: { AsyncThrowingStream { $0.finish() } })
        } operation: {
            try await createDefaultMachine(machines: machines, host: host)
            #expect(created.get()?.vmType == .krunkit)
            @Shared(.engineChoice) var choice
            $choice.withLock { $0 = .vz }
            try await createDefaultMachine(machines: machines, host: host)
            #expect(created.get()?.vmType == .vz)
            $choice.withLock { $0 = nil }
        }
    }

    @Test func oldSettingsStartTheDefaultMachine() throws {
        let decoded = try JSONDecoder().decode(DeskSettings.self, from: Data(#"{"launchAtLogin": true}"#.utf8))
        #expect(decoded.startDefaultMachineOnOpen)
        #expect(decoded.launchAtLogin)
        let off = DeskSettings(startDefaultMachineOnOpen: false)
        #expect(try JSONDecoder().decode(DeskSettings.self, from: JSONEncoder().encode(off)) == off)
    }
}

private final class LockedBox<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: T
    init(_ value: T) { self.value = value }
    func set(_ v: T) { lock.lock(); value = v; lock.unlock() }
    func get() -> T { lock.lock(); defer { lock.unlock() }; return value }
}
