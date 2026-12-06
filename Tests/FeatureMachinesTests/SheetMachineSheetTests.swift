import ComposableArchitecture
import DeskKit
import Foundation
import ConcurrencyExtras
import Testing
@testable import FeatureMachines

private let host = HostResources(cpuCount: 10, memoryBytes: 32 << 30, diskFreeBytes: 400 << 30)
private let existing = MachineConfig(name: "default", cpus: 2, memoryGiB: 4, diskGiB: 100)

@MainActor
private func ready(_ mode: MachineSheetFeature.Mode = .create, config: MachineConfig = MachineConfig(name: ""), original: MachineConfig? = nil,
                   configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<MachineSheetFeature> {
    var s = MachineSheetFeature.State(mode: mode, config: config)
    s.host = host
    s.existingNames = ["default", "work"]
    s.original = original
    s.load = .ready
    return TestStore(initialState: s) { MachineSheetFeature() } withDependencies: { configure(&$0) }
}

@MainActor
@Suite struct MachineSheetTests {
    @Test func S20_newDefaults() async {
        let store = TestStore(initialState: MachineSheetFeature.State()) { MachineSheetFeature() } withDependencies: {
            $0.systemClient.hostResources = { host }
            $0.machinesClient.list = { [Machine(name: "default", status: .running)] }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded) {
            $0.host = host
            $0.existingNames = ["default"]
            $0.load = .ready
        }
        let c = store.state.config
        #expect(c.name.isEmpty && c.runtime == .docker && c.vmType == .vz && c.cpus == 2 && c.memoryGiB == 2 && c.diskGiB == 100)
        #expect(!c.kubernetes && !c.vzRosetta && !c.activate)
        #expect(!store.state.canSave)
    }

    @Test func S21_nameRules() async {
        let store = ready()
        await store.send(.nameChanged("Work_Machine")) { $0.config.name = "Work_Machine" }
        #expect(store.state.nameProblem == MachineFlags.nameProblemWords && !store.state.canSave)
        await store.send(.nameChanged("-x")) { $0.config.name = "-x" }
        #expect(store.state.nameProblem != nil)
        await store.send(.nameChanged("work-2")) { $0.config.name = "work-2" }
        #expect(store.state.nameProblem == nil && store.state.canSave)
    }

    @Test func S22_nameUnique() async {
        let store = ready()
        await store.send(.nameChanged("default")) { $0.config.name = "default" }
        #expect(store.state.nameProblem == MachineFlags.nameTakenWords && !store.state.canSave)
    }

    @Test func S23_hostBounds() async {
        let store = ready()
        #expect(store.state.cpuRange == 1...10 && store.state.memoryRange == 1...32)
        await store.send(.cpusChanged(64)) { $0.config.cpus = 10 }
        await store.send(.cpusChanged(0)) { $0.config.cpus = 1 }
        await store.send(.memoryChanged(99)) { $0.config.memoryGiB = 32 }
        await store.send(.memoryChanged(8)) { $0.config.memoryGiB = 8 }
    }

    @Test func S24_diskGrowOnly() async {
        let store = ready(.edit("default"), config: existing, original: existing)
        #expect(store.state.diskRange.lowerBound == 100 && store.state.diskRange.upperBound == 2000)
        await store.send(.diskChanged(50))
        await store.send(.diskChanged(200)) { $0.config.diskGiB = 200 }
        await store.send(.diskChanged(900)) { $0.config.diskGiB = 900 }
        await store.send(.diskChanged(9000)) { $0.config.diskGiB = 2000 }
    }

    @Test func S25_choices() async {
        let store = ready()
        await store.send(.runtimeChanged(.containerd)) { $0.config.runtime = .containerd }
        await store.send(.vmTypeChanged(.qemu)) {
            $0.config.vmType = .qemu
            $0.config.mountType = .sshfs
        }
        await store.send(.archChanged(.x86_64)) { $0.config.arch = .x86_64 }
        await store.send(.nameChanged("intel")) { $0.config.name = "intel" }
        #expect(store.state.summary.contains("--runtime containerd") && store.state.summary.contains("--vm-type qemu") && store.state.summary.contains("--arch x86_64"))
    }

    @Test func S26_rosetta() async {
        let store = ready()
        #expect(store.state.rosettaAllowed)
        await store.send(.rosettaToggled(true)) { $0.config.vzRosetta = true }
        await store.send(.archChanged(.x86_64)) {
            $0.config.arch = .x86_64
            $0.config.vzRosetta = false
        }
        await store.send(.rosettaToggled(true))
        #expect(!store.state.rosettaAllowed && !store.state.config.vzRosetta)
        await store.send(.archChanged(.aarch64)) { $0.config.arch = .aarch64 }
        await store.send(.rosettaToggled(true)) { $0.config.vzRosetta = true }
        await store.send(.vmTypeChanged(.qemu)) {
            $0.config.vmType = .qemu
            $0.config.mountType = .sshfs
            $0.config.vzRosetta = false
        }
    }

    @Test func S27_kubernetes() async {
        let store = ready()
        await store.send(.kubernetesToggled(true)) { $0.config.kubernetes = true }
        await store.send(.kubernetesVersionChanged(" v1.33.4+k3s1 ")) { $0.config.kubernetesVersion = "v1.33.4+k3s1" }
        await store.send(.kubernetesToggled(false)) {
            $0.config.kubernetes = false
            $0.config.kubernetesVersion = nil
        }
    }

    @Test func S28_mounts() async {
        let store = ready()
        await store.send(.addMountTapped)
        await store.send(.newMountPathChanged("/Users/me/src")) { $0.newMountPath = "/Users/me/src" }
        await store.send(.addMountTapped) {
            $0.config.mounts = [MachineMount(location: "/Users/me/src")]
            $0.newMountPath = ""
        }
        await store.send(.newMountPathChanged("/Users/me/src")) { $0.newMountPath = "/Users/me/src" }
        await store.send(.addMountTapped)
        await store.send(.mountWritableToggled(0)) { $0.config.mounts[0].writable = true }
        await store.send(.mountWritableToggled(5))
        await store.send(.removeMountTapped(0)) { $0.config.mounts = [] }
        await store.send(.removeMountTapped(0))
    }

    @Test func S29_mountType() async {
        let store = ready()
        await store.send(.vmTypeChanged(.qemu)) {
            $0.config.vmType = .qemu
            $0.config.mountType = .sshfs
        }
        await store.send(.mountTypeChanged(.ninep)) { $0.config.mountType = .ninep }
    }

    @Test func S30_activate() async {
        let store = ready(config: MachineConfig(name: "a"))
        #expect(store.state.summary.contains("--activate=false"))
        await store.send(.activateToggled(true)) { $0.config.activate = true }
        #expect(store.state.summary.hasSuffix("--activate"))
    }

    @Test func S31_editReadOnly() async {
        let store = ready(.edit("default"), config: existing, original: existing)
        await store.send(.nameChanged("other"))
        await store.send(.runtimeChanged(.incus))
        await store.send(.vmTypeChanged(.qemu))
        await store.send(.archChanged(.x86_64))
        #expect(store.state.config == existing && store.state.title == "Edit Machine" && store.state.saveTitle == "Save and Start")
    }

    @Test func S32_summaryCreate() async {
        var c = MachineConfig(name: "work-2", cpus: 4, memoryGiB: 8, diskGiB: 120, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1", mounts: [MachineMount(location: "/a"), MachineMount(location: "/b", writable: true)])
        c.vzRosetta = true
        #expect(MachineFlags.summary(c) == "colima start --profile work-2 --cpus 4 --memory 8 --disk 120 --vm-type vz --runtime docker --arch host --kubernetes --kubernetes-version v1.33.4+k3s1 --vz-rosetta --mount /a --mount /b:w --mount-type virtiofs --activate=false")
        #expect(MachineFlags.summary(MachineConfig(name: "")).contains("--profile <name>"))
    }

    @Test func S33_summaryEdit() async {
        let store = ready(.edit("default"), config: existing, original: existing)
        #expect(!store.state.hasChanges && !store.state.canSave)
        await store.send(.cpusChanged(4)) { $0.config.cpus = 4 }
        #expect(store.state.summary == "colima start --profile default --cpus 4" && store.state.canSave)
    }

    /// Create: the form becomes the progress at once (T9), the page runs the create (delegate), the operation's lines reach the sheet, the
    /// elapsed time ticks, the page's end closes it (S34).
    @Test func S34_create() async {
        let clock = TestClock()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        let store = ready(config: MachineConfig(name: "work-2")) {
            $0.continuousClock = clock
            $0.date.now = t0
        }
        #expect(store.state.estimate == "Usually takes under a minute.")
        await store.send(.saveTapped) {
            $0.isSaving = true
            $0.phase = .creating
            $0.createStarted = t0
            $0.now = t0
        }
        #expect(store.state.title == "Creating work-2")
        await store.receive(\.delegate.create)
        let op = DeskOperation(kind: .create, machine: "work-2", progress: ["Starting vm…"], state: .running, started: t0)
        await store.send(.operationUpdated(op)) { $0.operation = op }
        await store.send(.operationUpdated(DeskOperation(kind: .create, machine: "other", state: .running)))
        await clock.advance(by: .seconds(1))
        await store.receive(\.tick)
        await store.send(.createFinished(nil)) {
            $0.isSaving = false
            $0.phase = .form
        }
        await store.receive(\.delegate.saved)
    }

    @Test func S35_save() async {
        let edited = LockIsolated<[MachineConfig]>([])
        let store = ready(.edit("default"), config: existing, original: existing) { $0.machinesClient.edit = { c in edited.withValue { $0.append(c) } } }
        await store.send(.memoryChanged(8)) { $0.config.memoryGiB = 8 }
        await store.send(.saveTapped) { $0.isSaving = true }
        await store.receive(\.saved) { $0.isSaving = false }
        await store.receive(\.delegate.saved)
        #expect(edited.value.first?.memoryGiB == 8)
    }

    /// A failed create shows the failure (Colima's message, Try Again); Try Again over a partly made machine asks to delete it first (S36, T5).
    @Test func S36_createFails() async {
        let clock = TestClock()
        let store = ready(config: MachineConfig(name: "work-2")) {
            $0.continuousClock = clock
            $0.date.now = Date(timeIntervalSince1970: 0)
        }
        store.exhaustivity = .off
        await store.send(.saveTapped)
        await store.receive(\.delegate.create)
        let boom = DeskError(.commandFailed, "error starting vm: exit status 1")
        await store.send(.createFinished(boom, leftover: true)) {
            $0.isSaving = false
            $0.phase = .failed(boom)
            $0.leftover = true
        }
        #expect(store.state.title == "Couldn't create work-2")
        await store.send(.tryAgainTapped) { $0.confirm = .deleteAndTryAgain }
        await store.send(.deleteAndTryAgainConfirmed) {
            $0.confirm = nil
            $0.phase = .creating
            $0.isSaving = true
            $0.leftover = false
        }
        await store.receive(\.delegate.tryAgain)
        // No leftover: Try Again creates at once.
        await store.send(.createFinished(boom, leftover: false)) { $0.phase = .failed(boom) }
        await store.send(.tryAgainTapped) { $0.phase = .creating }
        await store.receive(\.delegate.tryAgain)
        await store.send(.createFinished(boom)) { $0.phase = .failed(boom) }
        await store.send(.closeTapped)
        await store.receive(\.delegate.cancelled)
    }

    @Test func S37_cancel() async {
        let store = ready()
        await store.send(.cancelTapped)
        await store.receive(\.delegate.cancelled)
    }

    @Test func S38_hostFails() async {
        let attempts = LockIsolated(0)
        let store = TestStore(initialState: MachineSheetFeature.State()) { MachineSheetFeature() } withDependencies: {
            $0.systemClient.hostResources = {
                attempts.withValue { $0 += 1 }
                if attempts.value == 1 { throw DeskError.colimaNotInstalled }
                return host
            }
            $0.machinesClient.list = { [] }
        }
        await store.send(.onAppear)
        await store.receive(\.loadFailed) { $0.load = .failed("Colima is not installed. Install it with Homebrew: brew install colima.") }
        #expect(!store.state.canSave)
        await store.send(.retryTapped) { $0.load = .loading }
        await store.receive(\.loaded) {
            $0.host = host
            $0.load = .ready
            $0.config.activate = true
        }
    }

    @Test func S39_smallHost() async {
        let small = HostResources(cpuCount: 1, memoryBytes: 1 << 30, diskFreeBytes: 50 << 30)
        let store = TestStore(initialState: MachineSheetFeature.State()) { MachineSheetFeature() } withDependencies: {
            $0.systemClient.hostResources = { small }
            $0.machinesClient.list = { [] }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded) {
            $0.host = small
            $0.load = .ready
            $0.config.cpus = 1
            $0.config.memoryGiB = 1
            $0.config.activate = true
        }
    }

    @Test func S41_colimaNamesReserved() async {
        #expect(MachineFlags.nameProblem("colima", existing: ["default", "work"], isNew: true) == MachineFlags.nameReservedWords)
        #expect(MachineFlags.nameProblem("colima-work", existing: ["default", "work"], isNew: true) == MachineFlags.nameReservedWords)
        #expect(MachineFlags.nameProblem("colimary", existing: ["default"], isNew: true) == nil)
        // Uniqueness compares Colima's short name.
        #expect(MachineFlags.nameProblem("work", existing: ["colima-work"], isNew: true) == MachineFlags.nameTakenWords)
        let store = ready()
        await store.send(.nameChanged("colima")) { $0.config.name = "colima" }
        #expect(!store.state.canSave)
    }

    /// Cancel while Create runs asks first; Stop and Delete hands the stop to the page; Hide closes the sheet and the create goes on (S40).
    @Test func S40_cancelWhileCreatingAsks() async {
        let clock = TestClock()
        let store = ready(config: MachineConfig(name: "work-2")) {
            $0.continuousClock = clock
            $0.date.now = Date(timeIntervalSince1970: 0)
        }
        store.exhaustivity = .off
        await store.send(.saveTapped)
        await store.receive(\.delegate.create)
        await store.send(.cancelTapped) { $0.confirm = .stopCreating }
        await store.send(.keepCreatingTapped) { $0.confirm = nil }
        await store.send(.stopCreatingTapped) { $0.confirm = .stopCreating }
        await store.send(.stopCreatingConfirmed) { $0.confirm = nil }
        await store.receive(\.delegate.stopCreating)
        await store.send(.hideTapped)
        await store.receive(\.delegate.hide)
        await store.send(.createFinished(DeskError(.cancelled, "Cancelled")))
    }

    /// The first machine becomes docker's target by itself and says how long it takes (D-037, T10).
    @Test func S20_firstMachineActivates() async {
        let store = TestStore(initialState: MachineSheetFeature.State()) { MachineSheetFeature() } withDependencies: {
            $0.systemClient.hostResources = { host }
            $0.machinesClient.list = { [] }
        }
        await store.send(.onAppear)
        await store.receive(\.loaded) {
            $0.host = host
            $0.load = .ready
            $0.config.activate = true
        }
        #expect(store.state.estimate == "The first machine downloads about 300 MB and takes 1 to 5 minutes.")
    }

    /// virtiofs needs vz: a qemu machine does not offer it and ignores it; on edit the mount type is fixed.
    @Test func S42_mountTypeRules() async {
        let store = ready()
        await store.send(.vmTypeChanged(.qemu)) { $0.config.vmType = .qemu; $0.config.mountType = .sshfs }
        #expect(!store.state.mountTypes.contains(.virtiofs))
        await store.send(.mountTypeChanged(.virtiofs))
        #expect(store.state.config.mountType == .sshfs)
        await store.send(.mountTypeChanged(.ninep)) { $0.config.mountType = .ninep }
        let edit = ready(.edit("default"), config: existing, original: existing)
        await edit.send(.mountTypeChanged(.sshfs))
        #expect(edit.state.config.mountType == existing.mountType)
    }

    /// Editing a running machine: Colima applies a change only by starting, so one Save restarts it, and the sheet says so (a-rev-1-11).
    @Test func S43_runningMachineSaveAndRestart() async {
        let log = LockIsolated<[String]>([])
        let store = ready(.edit("default"), config: existing, original: existing) {
            $0.machinesClient.edit = { c in log.withValue { $0.append("edit \(c.name)") } }
            $0.machinesClient.restart = { name in log.withValue { $0.append("restart \(name)") } }
            $0.machinesClient.start = { name in log.withValue { $0.append("start \(name)") } }
        }
        store.exhaustivity = .off
        await store.send(.loaded(host: host, names: ["default"], config: existing, running: true))
        await store.send(.cpusChanged(4))
        #expect(store.state.saveTitle == "Save and Restart" && store.state.startNote?.contains("Saving restarts it") == true && store.state.canSave)
        await store.send(.saveTapped)
        await store.receive(\.saved)
        await store.receive(\.delegate)
        #expect(log.value == ["edit default"])
    }

    /// Editing a stopped machine starts it (Colima has no save without start, b-rev-1-14): the sheet says so before the person saves.
    @Test func S44_stoppedMachineSaveStartsIt() async {
        let log = LockIsolated<[String]>([])
        let store = ready(.edit("default"), config: existing, original: existing) {
            $0.machinesClient.edit = { c in log.withValue { $0.append("edit \(c.name)") } }
        }
        store.exhaustivity = .off
        await store.send(.loaded(host: host, names: ["default"], config: existing, running: false))
        await store.send(.cpusChanged(4))
        #expect(store.state.saveTitle == "Save and Start")
        #expect(store.state.startNote == "default is stopped. Saving starts it, because Colima applies changes only by starting the machine.")
        await store.send(.saveTapped)
        await store.receive(\.saved)
        #expect(log.value == ["edit default"])
        // a new machine has no such note
        #expect(ready().state.startNote == nil)
    }

    /// The disk of a new machine is not capped by the free space of the Mac (m3-rev-1-04): the sheet warns instead.
    @Test func S45_diskIsNotCappedByFreeSpace() async {
        let tight = HostResources(cpuCount: 4, memoryBytes: 16 << 30, diskFreeBytes: 35 << 30)
        let store = TestStore(initialState: MachineSheetFeature.State()) { MachineSheetFeature() } withDependencies: {
            $0.systemClient.hostResources = { tight }
            $0.machinesClient.list = { [] }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        #expect(store.state.config.diskGiB == MachineConfig(name: "").diskGiB)
        #expect(store.state.diskRange.upperBound >= 1000)
        #expect(store.state.diskWarning?.contains("35 GB free") == true)
        await store.send(.diskChanged(30))
        #expect(store.state.diskWarning == nil)
    }
}
