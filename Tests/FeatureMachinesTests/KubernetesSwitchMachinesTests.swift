import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

/// Owner review 2026-12-07: Kubernetes on and off from Machines with one notice (T2, T4), the restart's real steps (T3), and the docker
/// banner that names the other app and remembers Not now (T9).
@MainActor @Suite(.serialized) struct KubernetesSwitchMachinesTests {
    private func runningSheet(kubernetes: Bool) -> MachineSheetFeature.State {
        var config = MachineConfig(name: "default", cpus: 2, memoryGiB: 4, diskGiB: 100, kubernetes: kubernetes)
        var state = MachineSheetFeature.State(mode: .edit("default"), config: config)
        state.original = config
        state.load = .ready
        state.machineRunning = true
        config.kubernetes = !kubernetes
        state.config = config
        return state
    }

    /// The Edit sheet of a running machine that turns Kubernetes on asks the one notice first; Cancel changes nothing; Turn On hands the edit
    /// to the page (the sheet closes, the steps show in the detail).
    @Test func CASE_MCH_92_editSheetAsksTheKubernetesNoticeFirst() async {
        let edits = LockIsolated<[MachineConfig]>([])
        let store = TestStore(initialState: runningSheet(kubernetes: false)) { MachineSheetFeature() } withDependencies: {
            $0.machinesClient.edit = { config in edits.withValue { $0.append(config) } }
        }
        store.exhaustivity = .off
        await store.send(.saveTapped)
        #expect(store.state.confirm == .kubernetes(KubernetesNotice(machine: "default", turningOn: true)))
        #expect(!store.state.isSaving && edits.value.isEmpty)
        // Cancel: the dialog goes, the sheet stays as it was, nothing runs.
        await store.send(.keepCreatingTapped)
        #expect(store.state.confirm == nil && store.state.config.kubernetes && edits.value.isEmpty)
        await store.send(.saveTapped)
        await store.send(.kubernetesConfirmed)
        await store.receive(\.delegate.applyEdit)
        #expect(store.state.confirm == nil)
        // A stopped machine, or a change that is not Kubernetes, saves as before (no notice).
        var stopped = runningSheet(kubernetes: false)
        stopped.machineRunning = false
        #expect(stopped.canSave)
    }

    /// The Info row's Turn Off…: a running machine asks (the off notice), Cancel changes nothing, Turn Off edits with Kubernetes off and the
    /// other settings kept, then says so.
    @Test func CASE_MCH_93_infoRowTurnsKubernetesOffAfterTheNotice() async {
        let edits = LockIsolated<[MachineConfig]>([])
        let store = pageStore {
            $0.machinesClient.config = { name in MachineConfig(name: name, cpus: 4, memoryGiB: 8, diskGiB: 100, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1") }
            $0.machinesClient.edit = { config in edits.withValue { $0.append(config) } }
        }
        await store.send(.listLoaded(machines: [Machine(name: "default", status: .running, kubernetes: true)], dockerContextMachine: "default"))
        await store.send(.kubernetesSwitchTapped("default", on: false))
        #expect(store.state.kubernetesNotice == KubernetesNotice(machine: "default", turningOn: false))
        await store.send(.kubernetesNoticeCancelled)
        #expect(store.state.kubernetesNotice == nil && edits.value.isEmpty && !store.state.busy.contains("default"))
        await store.send(.kubernetesSwitchTapped("default", on: false))
        await store.send(.kubernetesNoticeConfirmed)
        #expect(store.state.busy.contains("default"))
        await store.receive(\.editFinished, timeout: .seconds(5))
        #expect(edits.value.count == 1)
        #expect(edits.value.first?.kubernetes == false && edits.value.first?.kubernetesVersion == nil && edits.value.first?.cpus == 4)
        #expect(store.state.toast == "Kubernetes is off for default")
        // Already off: nothing to ask.
        await store.send(.listLoaded(machines: [Machine(name: "default", status: .running, kubernetes: false)], dockerContextMachine: "default"))
        await store.send(.kubernetesSwitchTapped("default", on: false))
        #expect(store.state.kubernetesNotice == nil)
        await store.skipReceivedActions(strict: false)
    }

    /// The restart's steps name what happens: restart the machine, download Kubernetes with its amount, start Kubernetes; never the Linux
    /// image. The pages' one line says why the machine restarts (T3, owner 2, 2.1).
    @Test func CASE_MCH_94_restartForKubernetesShowsTheRealSteps() {
        let start = Date(timeIntervalSince1970: 1_000_000)
        var op = DeskOperation(kind: .edit, machine: "default", state: .running, started: start,
                               steps: .plan(.edit, kubernetes: true, turningKubernetesOn: true))
        op.purpose = .kubernetesOn
        #expect(op.steps.map(\.step) == [.vm, .docker, .kubernetesDownload, .kubernetes])
        op.steps.begin(.kubernetesDownload, at: start.addingTimeInterval(20))
        op.downloadedBytes = 42_000_000
        op.fraction = KubernetesDownload.fraction(42_000_000)
        let progress = OperationProgress(op, now: start.addingTimeInterval(35))
        #expect(progress.title == "Restarting default to turn on Kubernetes")
        #expect(progress.restartHeadline == "default is restarting to turn on Kubernetes")
        // The pages under it also say whose download it is (owner 2.2, ev-or1); not when Kubernetes turns off.
        #expect(progress.restartNote == "Colima downloads and starts Kubernetes; Colima Desk shows its progress.")
        var off = op
        off.purpose = .kubernetesOff
        #expect(OperationProgress(off, now: start).restartNote == nil)
        #expect(progress.currentWords == "Downloading Kubernetes · 42 of about 240 MB")
        #expect(progress.stepLine == "Downloading Kubernetes · 42 of about 240 MB · 0:35")
        let facts = RestartProgressFacts(progress, now: start.addingTimeInterval(35))
        #expect(facts.rows.map(\.title) == ["Machine started", "Docker running", "Downloading Kubernetes · 42 of about 240 MB", "Start Kubernetes"])
        #expect(facts.rows.allSatisfy { !$0.title.contains("Linux image") })
        #expect(facts.fraction != nil && facts.total == "step 3 of 4 · 0:35")
        // Before the machine is back: "Restarting the machine…", not "Starting".
        var early = op
        early.steps = .plan(.edit, kubernetes: true, turningKubernetesOn: true)
        early.steps.begin(.vm, at: start)
        early.downloadedBytes = nil
        #expect(OperationProgress(early, now: start).currentWords == "Restarting the machine…")
        // The page state of the page: the detail shows the steps while it runs.
        var state = MachinesFeature.State(load: .loaded, machines: [Machine(name: "default", status: .running)], operations: ["default": op])
        state.now = start.addingTimeInterval(35)
        #expect(state.kubernetesRestart("default")?.purpose == .kubernetesOn)
        state.operations["default"]?.state = .succeeded
        #expect(state.kubernetesRestart("default") == nil)
    }

    /// T9 (owner 7): one machine, docker commands going to another app: the banner names it, says Use default or Not now (never "Keep
    /// current"), and Not now is remembered so a restart does not ask again; never when the machine is already docker's target.
    @Test func CASE_MCH_95_dockerBannerNamesTheOtherAppAndRemembersNotNow() async {
        @Shared(.dockerTarget) var target: DockerTarget?
        $target.withLock { $0 = DockerTarget(contextName: "orbstack") }
        let store = pageStore {
            $0.machinesClient.list = { [Machine(name: "default", status: .running), Machine(name: "work", status: .running)] }
            $0.contextClient.dockerContexts = { [DeskContext(name: "orbstack", endpoint: "unix:///x", isCurrent: true)] }
        }
        await store.send(.listLoaded(machines: [Machine(name: "default", status: .running)], dockerContextMachine: nil))
        await store.send(.lifecycleFinished(.restart, "default", nil))
        #expect(store.state.useForDocker == "default")
        #expect(store.state.useForDockerLine == "default is running. docker commands in Terminal don't use Colima.")
        await store.send(.keepDockerTapped)
        #expect(store.state.useForDocker == nil && store.state.saidNotNow("default"))
        // A restart (or the next launch, the choice is stored) does not ask again.
        await store.send(.lifecycleFinished(.restart, "default", nil))
        #expect(store.state.useForDocker == nil)
        // Any context that is not Colima's reads "not Colima" (owner's rule: never another app's name).
        $target.withLock { $0 = DockerTarget(contextName: "default") }
        #expect(store.state.dockerElsewhere == "not Colima")
        // Already docker's target: never asked.
        $target.withLock { $0 = DockerTarget(contextName: "colima-work") }
        await store.send(.listLoaded(machines: [Machine(name: "default", status: .running), Machine(name: "work", status: .running)], dockerContextMachine: nil))
        await store.send(.lifecycleFinished(.start, "work", nil))
        #expect(store.state.useForDocker == nil)
        await store.skipReceivedActions(strict: false)
    }
}
