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
            $0.hostClient.memoryBytes = { 16 << 30 }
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
        // The row's accessibility value names docker's machine (ListRow hides the badge's own id).
        var facts = MachineRowFacts(Machine(name: "default", status: .running), operation: nil, dockerContext: true)
        #expect(MachineRowFacts.accessibilityValue(facts) == "Running, docker commands use this machine, VZ engine")
        facts.dockerContext = false
        #expect(MachineRowFacts.accessibilityValue(facts) == "Running, VZ engine")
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
        await store.receive(\.sheet.presented.createFinished)
        #expect(store.state.sheet?.leftover == false)   // the list has no "work": nothing left behind
        await store.send(.sheet(.presented(.delegate(.tryAgain(MachineConfig(name: "work"), deleteFirst: true)))))
        await store.receive(\.createFinished)
        #expect(log.value == ["create work", "delete work true", "create work"])
        #expect(store.state.toast == "work is ready")
        await store.skipReceivedActions(strict: false)
    }

    /// A later machine created while docker commands go to default asks in place; Use switches docker commands in one click (T6, D-037).
    @Test func CASE_MCH_36_laterMachineAsksBeforeDockerMoves() async {
        let used = LockIsolated<[String]>([])
        let store = store {
            $0.machinesClient.create = { _ in }
            $0.machinesClient.list = { [Machine(name: "default", status: .running), Machine(name: "work", status: .running)] }
            $0.contextClient.dockerContexts = { [DeskContext(name: "colima", endpoint: "unix:///x", isCurrent: used.value.isEmpty),
                                                 DeskContext(name: "colima-work", endpoint: "unix:///y", isCurrent: !used.value.isEmpty)] }
            $0.contextClient.useDocker = { name in used.withValue { $0.append(name) } }
            $0.contextClient.kubeContexts = { [] }
        }
        await store.send(.listLoaded(machines: [Machine(name: "default", status: .running)], dockerContextMachine: "default"))
        await store.send(.newMachineTapped)
        await store.send(.sheet(.presented(.delegate(.create(MachineConfig(name: "work"))))))
        await store.receive(\.createFinished)
        #expect(store.state.useForDocker == "work")
        #expect(store.state.useForDockerLine == "work is running. docker commands in Terminal still go to default.")
        await store.skipReceivedActions(strict: false)
        #expect(store.state.useForDocker == "work")
        await store.send(.useForDockerTapped) { $0.useForDocker = nil }
        await store.receive(\.useForDockerFinished)
        #expect(used.value == ["colima-work"])
        #expect(store.state.toast == "docker commands now go to work.")
        // Keep default: the banner goes, nothing switches.
        await store.send(.keepDockerTapped)
        await store.skipReceivedActions(strict: false)
    }

    /// The empty page's Create Default Machine: recommended settings, activated, made in the page (T1, D-037).
    @Test func CASE_MCH_37_emptyPageCreatesTheDefaultMachine() async {
        let created = LockIsolated<[MachineConfig]>([])
        let store = store(machines: []) {
            $0.machinesClient.create = { c in created.withValue { $0.append(c) } }
            $0.hostClient.memoryBytes = { 8 << 30 }
        }
        await store.send(.onAppear)
        #expect(store.state.hostMemoryBytes == 8 << 30)
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        await store.receive(\.createFinished)
        #expect(created.value == [.recommended(hostMemoryBytes: 8 << 30, activate: true)])
        await store.send(.customizeDefaultTapped)
        await store.receive(\.newMachinePrefilled)
        #expect(store.state.sheet?.config == .recommended(hostMemoryBytes: 8 << 30, activate: true))   // the fake list stays empty
        await store.skipReceivedActions(strict: false)
        await store.skipInFlightEffects(strict: false)
    }

    /// Selecting a row is local to the page: the machine the other pages show changes only by Show Containers (ux-r2-13).
    @Test func CASE_MCH_38_selectionStaysOnThePage() async {
        @Shared(.selectedMachine) var shown = "default"
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = store(machines: [Machine(name: "default", status: .running), Machine(name: "work", status: .running)]) {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
        }
        await store.send(.select("work"))
        #expect(store.state.selectedMachine == "work")
        #expect(shown == "default")
        await store.send(.showContainers("work"))
        await store.skipReceivedActions(strict: false)
        await store.skipInFlightEffects(strict: false)
        #expect(opened.value == [NavigationRequest(page: .containers, machine: "work")])
    }

    /// While an operation runs the row says the step and the time so far, ticking each second; the tick stops with the last operation.
    @Test func CASE_MCH_39_rowTimeTicks() async {
        let clock = TestClock()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        let now = LockIsolated(t0.addingTimeInterval(41))
        let store = store {
            $0.continuousClock = clock
            $0.date = DateGenerator { now.value }
        }
        var steps: [OperationStep] = .plan(.start)
        steps.begin(.docker, at: t0)
        var op = DeskOperation(kind: .start, machine: "default", state: .running, started: t0, steps: steps)
        await store.send(.operationsUpdated([op]))
        #expect(store.state.rowFacts(store.state.machines[0]).line == "Starting Docker… 0:41")
        now.setValue(t0.addingTimeInterval(42))
        await clock.advance(by: .seconds(1))
        await store.receive(\.tick)
        #expect(store.state.rowFacts(store.state.machines[0]).line == "Starting Docker… 0:42")
        op.state = .succeeded
        await store.send(.operationsUpdated([op]))
        #expect(store.state.now == nil)
        await store.skipReceivedActions(strict: false)
    }

    /// The one-click create selects its row at once and the detail is the step view (download, machine, Docker, docker commands), with the
    /// time from the press; the page header says "1 machine · creating default", never "No machines" (items 1, 3; T4, T9).
    @Test func CASE_MCH_62_oneClickCreateShowsStepsInTheDetailAtOnce() async {
        let store = store(machines: []) { $0.machinesClient.create = { _ in try await Task.never() } }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        #expect(store.state.selectedMachine == "default")
        #expect(store.state.detail == nil, "no Info table of a machine that does not exist yet")
        let facts = store.state.createFacts("default")
        #expect(facts?.rows.map(\.title) == ["Download Linux image", "Start the machine", "Start Docker", "Set up docker commands"])
        #expect(facts?.total == "0:00")
        #expect(store.state.subtitle == "1 machine · creating default")
        #expect(store.state.now != nil, "the time ticks from the press")
        // Leaving the page stops the clock and clears it, so the next update on return starts a new one (it froze at 0:20, ev-or1).
        await store.send(.onDisappear)
        #expect(store.state.now == nil)
        await store.skipReceivedActions(strict: false)
        await store.send(.operationsUpdated([DeskOperation(kind: .create, machine: "default", state: .running, started: Date(timeIntervalSince1970: 0))]))
        #expect(store.state.now != nil, "the clock runs again on return")
        // A list read during the create (Colima does not list it yet) keeps the row selected.
        await store.send(.listLoaded(machines: [], dockerContextMachine: nil))
        #expect(store.state.selectedMachine == "default" && store.state.createFacts("default") != nil)
        await store.skipInFlightEffects(strict: false)
    }

    /// The download shows its amount, measured from Colima's cache: the step view "Downloading the Linux image · 120 of about 330 MB" with a
    /// determinate bar, the row "Downloading 120 MB"; with no file growing the bar is a stripe (item 2; T10).
    @Test func CASE_MCH_63_downloadAmountInTheStepsAndTheRow() async {
        let t0 = Date(timeIntervalSince1970: 0)
        let store = store(machines: []) { $0.machinesClient.create = { _ in try await Task.never() } }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(.download, at: t0)
        var op = DeskOperation(kind: .create, machine: "default", state: .running, started: t0, steps: steps)
        await store.send(.operationsUpdated([op]))
        #expect(store.state.createFacts("default")?.fraction == nil, "no file grows: a stripe")
        op.downloadedBytes = 120_000_000
        op.fraction = DownloadAmount.fraction(120_000_000)
        await store.send(.operationsUpdated([op]))
        let facts = store.state.createFacts("default")
        #expect(facts?.rows.first?.title == "Downloading the Linux image · 120 of about 330 MB")
        #expect(abs((facts?.fraction ?? 0) - 0.361) < 0.001)
        #expect(store.state.rowFacts(store.state.rows[0]).line == "Downloading 120 MB 0:00", "\(store.state.rowFacts(store.state.rows[0]).line)")
        // The file stopped growing at its size: Colima unpacks it (item 11).
        op.unpacking = true
        op.fraction = nil
        await store.send(.operationsUpdated([op]))
        #expect(store.state.createFacts("default")?.rows.first?.title == "Unpacking the Linux image…")
        #expect(store.state.createFacts("default")?.fraction == nil)
        #expect(store.state.rowFacts(store.state.rows[0]).line == "Unpacking image… 0:00")
        await store.skipInFlightEffects(strict: false)
    }

    /// At Colima's `done` the row reads Running with its facts once, the header counts it running and the detail is the normal one, while
    /// the command still closes and the list still reads it starting; the edge ends once the list reads it running (item 5).
    @Test func CASE_MCH_64_runningAtColimasDone() async {
        let t0 = Date(timeIntervalSince1970: 0)
        let starting = Machine(name: "default", status: .starting, cpus: 2, memoryBytes: 4 << 30, diskBytes: 100 << 30)
        let lists = LockIsolated(0)
        let clock = TestClock()
        let store = store(machines: []) {
            $0.machinesClient.create = { _ in try await Task.never() }
            $0.machinesClient.list = { lists.withValue { $0 += 1 }; return [starting] }
            $0.continuousClock = clock
        }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        await store.send(.listLoaded(machines: [starting], dockerContextMachine: nil))
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(.docker, at: t0)
        var op = DeskOperation(kind: .create, machine: "default", state: .running, started: t0, steps: steps)
        await store.send(.operationsUpdated([op]))
        #expect(store.state.rowFacts(starting).word == "Creating…")
        await store.skipReceivedActions(strict: false)
        let listsBefore = lists.value
        op.steps.finishAll(at: t0)
        op.progress = ["Done"]
        await store.send(.operationsUpdated([op]))
        // At done: the detail is told Running at once (before any list read), and one list read follows now (item 12).
        await store.receive(\.detail.machineUpdated)
        #expect(store.state.detail?.machine.status == .running)
        await store.skipReceivedActions(strict: false)
        #expect(lists.value == listsBefore + 1)
        await store.send(.listLoaded(machines: [starting], dockerContextMachine: nil))
        let row = store.state.rowFacts(starting)
        #expect(row.word == "Running" && !row.isBusy)
        #expect(row.line == "Docker · aarch64 · 2 CPU · 4 GB · 100 GB")
        // The done steps stay a moment ("docker commands use default" seen, EV3-01), then the normal detail.
        #expect(store.state.createFacts("default")?.rows.last?.title == "docker commands use default")
        await clock.advance(by: MachinesFeature.doneHold)
        await store.receive(\.createDoneShownEnded)
        #expect(store.state.createFacts("default") == nil, "the normal detail")
        await store.skipReceivedActions(strict: false)
        #expect(store.state.detail?.machine.status == .running)
        var running = starting
        running.status = .running
        await store.send(.listLoaded(machines: [running], dockerContextMachine: nil))
        #expect(store.state.doneEdge.isEmpty)
        await store.skipInFlightEffects(strict: false)
    }

    /// While creating, the placeholder row and the step view show the config being created (100 GB), never Colima's early report (item 4).
    @Test func CASE_MCH_65_whileCreatingTheConfigNotColimasEarlyReport() async {
        let store = store(machines: []) { $0.machinesClient.create = { _ in try await Task.never() } }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        #expect(store.state.rows.first?.diskBytes == 100 << 30, "\(store.state.rows)")
        #expect(MachineRowFacts.facts(store.state.creatingConfig("default")) == "Docker · 2 CPU · 4 GB · 100 GB")
        await store.skipInFlightEffects(strict: false)
    }

    /// Cancel… in the detail's step view asks first; Stop and Delete cancels the queued create (T4).
    @Test func CASE_MCH_66_cancelFromTheDetailStepView() async {
        let cancelled = LockIsolated<[UUID]>([])
        let store = store(machines: []) {
            $0.machinesClient.create = { _ in try await Task.never() }
            $0.operationsClient.cancel = { id in cancelled.withValue { $0.append(id) } }
        }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        let op = DeskOperation(kind: .create, machine: "default", state: .running, steps: .plan(.create, activate: true))
        await store.send(.operationsUpdated([op]))
        await store.send(.createCancelTapped("default"))
        #expect(store.state.cancelCreating == "default")
        await store.send(.createCancelKept)
        #expect(store.state.cancelCreating == nil)
        await store.send(.createCancelTapped("default"))
        await store.send(.createCancelConfirmed)
        await store.skipReceivedActions(strict: false)
        #expect(cancelled.value == [op.id])
        await store.skipInFlightEffects(strict: false)
    }

    /// The row's step words are short (the column is 352 wide at 1280 px); the full sentence is in the step view (item 6).
    @Test func CASE_MCH_67_rowStepWordsAreShort() {
        let t0 = Date(timeIntervalSince1970: 0)
        // Step 4 never runs on its own: it waits its turn while Docker or Kubernetes runs (EV4-01), whose words the row shows.
        for step in MachineStep.allCases where step != .dockerCommands {
            var steps: [OperationStep] = .plan(.create, kubernetes: true, activate: true)
            steps.begin(step, at: t0)
            var op = DeskOperation(kind: .create, machine: "default", state: .running, started: t0, steps: steps)
            if step == .download { op.downloadedBytes = 329_000_000 }
            let line = MachineRowFacts(Machine(name: "default", status: .starting), operation: op, dockerContext: false, now: t0.addingTimeInterval(599)).line
            #expect(line.count <= 26, "\(line)")
        }
    }

    /// A one-click create that fails reads like the sheet: the step view keeps the failed step red, Colima's message alone (no 300-character
    /// command), what to do and Try Again, which asks first about the partly made machine; the toast is short (T5, item 9).
    @Test func CASE_MCH_68_oneClickCreateFailureLikeTheSheet() async {
        let half = Machine(name: "default", status: .stopped)
        let listed = LockIsolated<[Machine]>([])
        let creates = LockIsolated<[MachineConfig]>([])
        let deletes = LockIsolated<[String]>([])
        let boom = DeskError(.commandFailed, "error starting vm: exit status 1",
                             recovery: "Run colima start --profile default --cpus 2 --memory 4 --disk 100 --activate=true in a terminal for the full output")
        let store = store(machines: []) {
            $0.machinesClient.list = { listed.value }
            $0.machinesClient.create = { config in
                creates.withValue { $0.append(config) }
                if creates.value.count == 1 { listed.setValue([half]); throw boom }
                try await Task.never()
            }
            $0.machinesClient.delete = { name, _ in deletes.withValue { $0.append(name) } }
        }
        // The queue reports the failed operation before the create call throws.
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(.vm, at: Date(timeIntervalSince1970: 0))
        steps.fail(at: Date(timeIntervalSince1970: 50))
        await store.send(.operationsUpdated([DeskOperation(kind: .create, machine: "default", state: .failed, error: boom, started: Date(timeIntervalSince1970: 0), steps: steps)]))
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        await store.receive(\.createFinished)
        await store.receive(\.createFailed)
        #expect(store.state.toast == "Couldn't create default.")
        #expect(store.state.createFailures["default"]?.message == "error starting vm: exit status 1.")
        #expect(store.state.createFailures["default"]?.leftover == true)
        let facts = store.state.createFacts("default")
        #expect(facts?.failedStep == .vm)
        #expect(CreateProgressFacts.whatToDo(facts?.failedStep) == "Check free disk space and try again.")
        #expect(store.state.selectedMachine == "default")
        await store.send(.createRetryTapped("default"))
        #expect(store.state.retryCreating == "default", "asks first: Colima left a partly made machine")
        await store.send(.createRetryConfirmed)
        await store.skipReceivedActions(strict: false)
        #expect(deletes.value == ["default"] && creates.value.count == 2)
        #expect(store.state.createFailures.isEmpty && store.state.createFacts("default") != nil)
        await store.skipInFlightEffects(strict: false)
    }

    /// A double-click on a stopped machine's row starts it (like OrbStack); on a running one it only selects (parity M4, item 10).
    @Test func CASE_MCH_69_doubleClickStartsAStoppedMachine() async {
        let started = LockIsolated<[String]>([])
        let store = store(machines: [Machine(name: "default", status: .running), Machine(name: "work", status: .stopped)]) {
            $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
        }
        await store.send(.rowDoubleClicked("default"))
        await store.send(.rowDoubleClicked("work"))
        await store.receive(\.lifecycle)
        await store.skipReceivedActions(strict: false)
        #expect(store.state.selectedMachine == "work")
        #expect(started.value == ["work"])
        await store.skipInFlightEffects(strict: false)
    }

    /// Step 4 "Set up docker commands" waits its turn while Docker starts (Colima makes the context then) and reads done ("docker commands use default") for
    /// `doneHold` (0.6 s) after Colima's done, then the detail is the running machine; a create that does not take docker switches at once (EV3-01).
    @Test func CASE_MCH_91_dockerCommandsStepWaitsThenDoneBeforeTheSwitch() async {
        let t0 = Date(timeIntervalSince1970: 0)
        let clock = TestClock()
        let starting = Machine(name: "default", status: .starting)
        let store = store(machines: []) {
            $0.machinesClient.create = { _ in try await Task.never() }
            $0.machinesClient.list = { [starting] }
            $0.continuousClock = clock
        }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(.docker, at: t0)
        steps.begin(.dockerCommands, at: t0)
        var op = DeskOperation(kind: .create, machine: "default", state: .running, started: t0, steps: steps)
        await store.send(.operationsUpdated([op]))
        let running = store.state.createFacts("default")?.rows.map(\.status)
        #expect(running == [.done, .done, .running, .waiting], "one step runs at a time: \(String(describing: running))")
        #expect(store.state.createFacts("default")?.isDone == false, "Cancel… shows while Docker starts")
        op.steps.finishAll(at: t0)
        op.progress = ["Done"]
        await store.send(.operationsUpdated([op]))
        #expect(store.state.isCreating("default"))
        #expect(store.state.createFacts("default")?.rows.map(\.title).last == "docker commands use default")
        #expect(store.state.createFacts("default")?.rows.allSatisfy { $0.status == .done } == true)
        #expect(store.state.createFacts("default")?.isDone == true, "no Cancel… once every step is done")
        await clock.advance(by: .milliseconds(500))
        #expect(store.state.createFacts("default") != nil, "still the done steps at 0.5 s")
        await clock.advance(by: .milliseconds(100))
        await store.receive(\.createDoneShownEnded)
        #expect(store.state.createFacts("default") == nil && store.state.createDoneShown.isEmpty)
        // Not docker's target (no step 4): the switch is at once.
        var later: [OperationStep] = .plan(.create)
        later.finishAll(at: t0)
        await store.send(.operationsUpdated([DeskOperation(kind: .create, machine: "work", state: .running, started: t0, steps: later)]))
        #expect(store.state.createDoneShown["work"] == nil)
        await store.skipInFlightEffects(strict: false)
    }
}
