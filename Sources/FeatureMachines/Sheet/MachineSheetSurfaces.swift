import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Snapshot surfaces of the machine sheet: every state. The Machines page list adds `MachineSheetSurfaces.surfaces` to its own.
public enum MachineSheetSurfaces {
    @MainActor
    static func sheet(_ id: String, scenario: Scenario = .busy20, height: Double = 1300, advanced: Bool? = nil, _ initial: @escaping @MainActor @Sendable () -> MachineSheetFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "machines-sheet.\(id)", scenario: scenario, width: 470, height: height) {
            AnyView(PaletteRoot { MachineSheetView(store: Store(initialState: initial()) { MachineSheetFeature() }, scrolls: false, advancedOpen: advanced) })
        }
    }

    @MainActor
    static func progressSheet(_ id: String, _ initial: @escaping @MainActor @Sendable () -> MachineSheetFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "machines-sheet.\(id)", scenario: .busy20, width: 470, height: 520) {
            AnyView(PaletteRoot { MachineSheetView(store: Store(initialState: initial()) { MachineSheetFeature() }, scrolls: false) })
        }
    }

    /// A sheet whose create runs (or failed), 0:50 in.
    static func creating(_ name: String = "work", step: MachineStep = .vm, failed: Bool = false, confirm: MachineSheetFeature.Confirm? = nil,
                         names: [String] = ["default"]) -> MachineSheetFeature.State {
        var s = ready(.create, MachineConfig(name: name, activate: names.isEmpty), names: names)
        let op = MachinesSamples.createOperation(name, step: step, failed: failed)
        s.operation = op
        s.createStarted = op.started
        s.now = op.started.addingTimeInterval(50)
        s.isSaving = !failed
        s.phase = failed ? .failed(op.error ?? DeskError(.commandFailed, "error")) : .creating
        s.leftover = failed
        s.confirm = confirm
        return s
    }

    static let host = HostResources(cpuCount: 10, memoryBytes: 32 << 30, diskFreeBytes: 400 << 30)

    static func ready(_ mode: MachineSheetFeature.Mode, _ config: MachineConfig, original: MachineConfig? = nil, names: [String] = ["default", "work"]) -> MachineSheetFeature.State {
        var s = MachineSheetFeature.State(mode: mode, config: config)
        s.host = host
        s.existingNames = names
        s.original = original
        s.load = .ready
        return s
    }

    static func engineReady(_ capability: EngineCapability, vmType: VMType) -> MachineSheetFeature.State {
        var config = MachineConfig.recommended(name: "work-2", hostMemoryBytes: 16 << 30, activate: false, vmType: vmType, engine: capability)
        config.name = "work-2"
        var s = ready(.create, config)
        s.engine = DefaultEngineFeature.State(capability: capability)
        return s
    }

    public static let surfaces: [SnapshotSurface] = {
        let edited = MachineConfig(name: "default", cpus: 2, memoryGiB: 4, diskGiB: 100, mounts: [MachineMount(location: "/Users/me", writable: true)])
        var longNames = MachineConfig(name: "an-extremely-long-machine-name-that-keeps-going-and-going", kubernetes: true, kubernetesVersion: "v1.33.4+k3s1")
        longNames.mounts = (1...8).map { MachineMount(location: "~/projects/very/deeply/nested/folder/number-\($0)/with/a/long/path", writable: $0 % 2 == 0) }
        var changed = edited
        changed.cpus = 4
        return MainActor.assumeIsolated { [
            sheet("new-empty") { ready(.create, MachineConfig(name: "")) },
            sheet("new-filled") { ready(.create, MachineConfig(name: "work-2", cpus: 4, memoryGiB: 8, runtime: .containerd, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1", mounts: [MachineMount(location: "/Users/me/src")])) },
            sheet("new-name-bad") { ready(.create, MachineConfig(name: "Work_Machine")) },
            sheet("new-name-taken") { ready(.create, MachineConfig(name: "default")) },
            sheet("new-rosetta") { ready(.create, MachineConfig(name: "fast", vzRosetta: true, activate: true)) },
            sheet("new-qemu") { ready(.create, MachineConfig(name: "intel", vmType: .qemu, arch: .x86_64, mountType: .sshfs)) },
            sheet("new-long-names") { ready(.create, longNames) },
            sheet("new-loading") { MachineSheetFeature.State() },
            sheet("new-host-error", scenario: .error, height: 420) { var s = MachineSheetFeature.State(); s.load = .failed("Colima is not installed. Install it with Homebrew: brew install colima."); return s },
            sheet("new-save-error") { var s = ready(.create, MachineConfig(name: "work-2")); s.saveError = "A machine named work-2 exists. Choose another name."; return s },
            sheet("new-first-machine") { ready(.create, MachineConfig(name: "default", activate: true), names: []) },
            sheet("new-advanced", height: 1300, advanced: true) { ready(.create, MachineConfig(name: "work-2")) },
            progressSheet("new-creating") { creating() },
            progressSheet("new-creating-download") { creating("default", step: .download, names: []) },
            progressSheet("new-create-failed") { creating(failed: true) },
            progressSheet("new-cancel-confirm") { creating(confirm: .stopCreating) },
            progressSheet("new-retry-confirm") { creating(failed: true, confirm: .deleteAndTryAgain) },
            // The Engine row (D-039).
            sheet("new-engine-krunkit") { engineReady(.eligible, vmType: .krunkit) },
            sheet("new-engine-vz") { engineReady(.eligible, vmType: .vz) },
            sheet("new-engine-krunkit-missing") { engineReady(.krunkitMissing, vmType: .vz) },
            sheet("new-engine-installing") {
                var s = engineReady(.krunkitMissing, vmType: .vz)
                s.engine.install = .init(lines: Array(EngineWords.sampleBrewLines.prefix(4)))
                return s
            },
            sheet("new-engine-not-eligible") { engineReady(EngineCapability(missing: .appleSilicon), vmType: .vz) },
            sheet("edit-engine") { var c = edited; c.vmType = .krunkit; return ready(.edit("default"), c, original: c) },
            sheet("edit-unchanged") { ready(.edit("default"), edited, original: edited) },
            sheet("edit-changed") { ready(.edit("default"), changed, original: edited) },
            // The one Kubernetes notice over the Edit sheet of a running machine (T2, T4).
            sheet("edit-kubernetes-notice") {
                var on = edited
                on.kubernetes = true
                var s = ready(.edit("default"), on, original: edited)
                s.machineRunning = true
                s.confirm = .kubernetes(KubernetesNotice(machine: "default", turningOn: true))
                return s
            },
        ] }
    }()
}
