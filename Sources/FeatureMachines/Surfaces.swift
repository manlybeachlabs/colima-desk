import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import SwiftUI

/// Sample states of the Machines page, as plain values (the snapshot surfaces and the tests use them).
public enum MachinesSamples {
    public static let gib: Int64 = 1 << 30

    public static let defaultMachine = Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 * gib, diskBytes: 100 * gib, vmType: .krunkit, kubernetes: false,
                                               dockerSocket: "~/.colima/default/docker.sock", address: "192.168.106.2")
    public static let work = Machine(name: "work", status: .stopped, cpus: 2, memoryBytes: 4 * gib, diskBytes: 60 * gib, runtime: .containerd)
    public static let cluster = Machine(name: "cluster", status: .running, cpus: 6, memoryBytes: 12 * gib, diskBytes: 120 * gib, kubernetes: true,
                                        dockerSocket: "~/.colima/cluster/docker.sock")
    public static let starting = Machine(name: "staging", status: .starting, cpus: 2, memoryBytes: 4 * gib, diskBytes: 60 * gib)
    public static let broken = Machine(name: "legacy", status: .error, arch: "x86_64", cpus: 2, memoryBytes: 2 * gib, diskBytes: 40 * gib, vmType: .qemu, mountType: .sshfs)
    public static let longName = Machine(name: "team-platform-integration-environment-with-a-very-long-profile-name-01", status: .running, cpus: 8, memoryBytes: 16 * gib,
                                         diskBytes: 200 * gib, dockerSocket: "~/.colima/team-platform/docker.sock")

    public static let mixed = [defaultMachine, work, cluster, starting, broken]

    public static let startingOperation = DeskOperation(kind: .start, machine: "staging", progress: ["INFO[0000] starting colima [profile=staging]", "INFO[0002] provisioning ..."],
                                                         fraction: 0.5, state: .running)

    public static let config = MachineConfig(name: "default", cpus: 4, memoryGiB: 8, diskGiB: 100, rootDiskGiB: 20, kubernetes: false, vzRosetta: true,
                                             mounts: [MachineMount(location: "~/code", writable: true)], networkAddress: true, dns: ["1.1.1.1"],
                                             env: ["HTTP_PROXY": "http://proxy.local:3128"], hostname: "colima", sshAgent: true)

    public static let usage = VMUsage(cpuPercent: 14, memoryUsedBytes: 2 * gib, memoryTotalBytes: 8 * gib, diskUsedBytes: 21 * gib, diskTotalBytes: 100 * gib, uptimeSeconds: 7_380)
    public static let engine = EngineInfo(version: "28.4.0", apiVersion: "1.51", os: "Ubuntu 24.04.3 LTS", kernel: "6.8.0-79-generic", containers: 20, running: 14, images: 12)

    public static func many(_ count: Int) -> [Machine] {
        (0..<count).map { index in
            var machine = index == 3 ? longName : Machine(name: "project-\(index + 1)", status: index % 5 == 0 ? .running : .stopped, cpus: 2 + index % 4,
                                                          memoryBytes: Int64(2 + index % 6) * gib, diskBytes: 60 * gib, runtime: index % 7 == 0 ? .containerd : .docker,
                                                          kubernetes: index % 6 == 0)
            if index == 0 { machine.name = "default" }
            return machine
        }
    }

    /// The Stats tab with five minutes of readings (a fixed shape, so pictures compare).
    public static func statsDetail(_ machine: Machine, memoryMB: Double = 1_610) -> MachineDetailFeature.State {
        var state = detail(machine, tab: .stats)
        let end = Date(timeIntervalSinceReferenceDate: 820_000_000)
        state.statsPoints = (0..<150).map { i in
            let x = Double(i)
            return MachineStatsPoint(time: end.addingTimeInterval(-298 + x * 2), cpuPercent: 18 + 9 * sin(x / 9),
                                     memoryBytes: Int64(memoryMB + memoryMB / 27 * sin(x / 23) + x * memoryMB / 2_000) << 20)
        }
        state.lastProcess = MachineProcessSample(pid: 4242, cpuTimeNanos: 1, memoryBytes: state.statsPoints.last?.memoryBytes ?? 0, wallNanos: 1)
        return state
    }

    public static func detail(_ machine: Machine, tab: MachineDetailFeature.Tab = .info, picture: MachineTerminalPicture? = nil) -> MachineDetailFeature.State {
        var state = MachineDetailFeature.State(machine: machine, tab: tab)
        var config = Self.config
        config.name = machine.name
        state.config = config
        if machine.status == .running {
            state.usage = usage
            state.engine = engine
        }
        state.picture = picture
        return state
    }

    @MainActor
    public static func store(load: MachinesFeature.Load = .loaded, machines: [Machine] = mixed, operations: [String: DeskOperation] = [:], selected: String? = "default",
                             detail: MachineDetailFeature.State? = nil, deleting: MachinesFeature.DeleteRequest? = nil, rowErrors: [String: String] = [:], toast: String? = nil) -> StoreOf<MachinesFeature> {
        var state = MachinesFeature.State(load: load, machines: machines, operations: operations, dockerContextMachine: machines.first { $0.name == "default" }?.name, selected: selected,
                                          detail: detail)
        state.deleting = deleting
        state.rowErrors = rowErrors
        state.toast = toast
        return Store(initialState: state) { MachinesFeature() }
    }

    /// The page while default restarts to turn Kubernetes on (T3): Docker up, Kubernetes downloading (42 MB measured), 0:35 in.
    @MainActor
    public static func restartingStore() -> StoreOf<MachinesFeature> {
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var steps: [OperationStep] = .plan(.edit, kubernetes: true, turningKubernetesOn: true)
        steps.begin(.docker, at: t0.addingTimeInterval(12))
        steps.begin(.kubernetesDownload, at: t0.addingTimeInterval(20))
        steps[0].started = t0
        var op = DeskOperation(kind: .edit, machine: "default", progress: ["Starting the machine…", "Provisioning docker…", "Provisioning Kubernetes…",
                                                                          "Downloading and installing Kubernetes…"], state: .running, started: t0, steps: steps)
        op.purpose = .kubernetesOn
        op.downloadedBytes = 42_000_000
        op.fraction = KubernetesDownload.fraction(42_000_000)
        var state = MachinesFeature.State(load: .loaded, machines: mixed, operations: ["default": op], dockerContextMachine: "default", selected: "default",
                                          detail: detail(defaultMachine))
        state.busy = ["default"]
        state.now = t0.addingTimeInterval(35)
        return Store(initialState: state) { MachinesFeature() }
    }

    /// The empty page with the engine read (D-039).
    @MainActor
    public static func emptyStore(_ capability: EngineCapability, chosen: VMType? = nil, install: DefaultEngineFeature.Install? = nil) -> StoreOf<MachinesFeature> {
        var state = MachinesFeature.State(load: .loaded, machines: [])
        state.engine = DefaultEngineFeature.State(capability: capability, chosen: chosen)
        state.engine.install = install
        return Store(initialState: state) { MachinesFeature() }
    }

    /// The page during a one-click create of `default` (the row selected, the detail the step view), fixed times: at the download (120 MB
    /// measured), at the machine step, or just past Colima's `done` while the list still reads it starting.
    @MainActor
    public static func creatingStore(step: MachineStep?) -> StoreOf<MachinesFeature> {
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        let config = MachineConfig.recommended(hostMemoryBytes: 16 << 30, activate: true)
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(step ?? .dockerCommands, at: t0.addingTimeInterval(step == .download ? 0 : 150))
        if step == .download || step == .vm { steps[0].started = t0 }
        if step == nil { steps.finishAll(at: t0.addingTimeInterval(170)) }
        var op = DeskOperation(kind: .create, machine: "default", progress: ["Starting colima [profile=default]", "Runtime: docker", "Downloading disk image…"],
                               state: .running, started: t0, steps: steps)
        if step == .download {
            op.downloadedBytes = 120_000_000
            op.fraction = DownloadAmount.fraction(120_000_000)
        } else {
            op.downloadedBytes = 332_354_401
            op.progress += ["Starting the instance `colima` with internal VM driver `vz`", "Waiting for SSH connection (1 of 5)"]
            if step == nil { op.progress += ["Provisioning docker…", "Starting docker…", "Done"] }
        }
        var machines: [Machine] = []
        if step != .download {
            machines = [Machine(name: "default", status: step == nil ? .starting : .stopped, cpus: 2, memoryBytes: 4 << 30, diskBytes: step == nil ? 100 << 30 : 20 << 30)]
        }
        var state = MachinesFeature.State(load: .loaded, machines: machines, operations: ["default": op], selected: "default")
        state.creating["default"] = config
        state.createStartedAt["default"] = t0
        state.now = t0.addingTimeInterval(step == .download ? 119 : step == .vm ? 158 : 171)
        if step == nil {
            state.creating = [:]
            state.doneEdge["default"] = t0.addingTimeInterval(170)
            var running = machines[0]
            running.status = .running
            state.dockerContextMachine = "default"
            state.detail = detail(running)
            state.toast = "default is ready. docker commands now use it."
        }
        return Store(initialState: state) { MachinesFeature() }
    }

    /// A one-click create of `default` that failed at the machine step and left a partly made machine (T5).
    @MainActor
    public static func createFailedStore() -> StoreOf<MachinesFeature> {
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var steps: [OperationStep] = .plan(.create, activate: true)
        steps.begin(.vm, at: t0.addingTimeInterval(150))
        steps.fail(at: t0.addingTimeInterval(158))
        let error = DeskError(.commandFailed, "error starting vm: exit status 1", recovery: "Run colima start --profile default in a terminal for the full output")
        let op = DeskOperation(kind: .create, machine: "default", progress: ["Starting colima [profile=default]", "Creating and starting the machine…"], state: .failed,
                               error: error, started: t0, steps: steps)
        var state = MachinesFeature.State(load: .loaded, machines: [Machine(name: "default", status: .stopped, cpus: 2, memoryBytes: 4 << 30, diskBytes: 20 << 30)],
                                          operations: ["default": op], selected: "default")
        state.createFailures["default"] = .init(config: .recommended(hostMemoryBytes: 16 << 30, activate: true), error: error, operation: op, leftover: true)
        state.rowErrors["default"] = MachineFailureText.short(error)
        return Store(initialState: state) { MachinesFeature() }
    }

    /// A create of `work` at its machine step, 0:50 in (fixed times, so pictures do not move).
    public static func createOperation(_ machine: String = "work", step: MachineStep = .vm, failed: Bool = false) -> DeskOperation {
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var steps: [OperationStep] = .plan(.create, activate: machine == "default")
        steps.begin(step, at: t0.addingTimeInterval(38))
        if step == .download { steps[0].started = t0 }
        if failed { steps.fail(at: t0.addingTimeInterval(50)) }
        let lines = step == .download ? ["Starting colima [profile=\(machine)]", "Downloading disk image…", "42% of 300 MiB"]
            : ["Starting colima [profile=\(machine)]", "Runtime: docker", "Creating and starting vm…"]
        return DeskOperation(kind: .create, machine: machine, progress: lines, fraction: step == .download ? 0.42 : nil, state: failed ? .failed : .running,
                             error: failed ? DeskError(.commandFailed, "error starting vm: exit status 1") : nil, started: t0, steps: steps)
    }
}

/// The snapshot surfaces of the Machines page (rendered by CastleUIRender), one per state.
public enum MachinesSurfaces {
    @MainActor
    private static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 872, height: Double = 628, store: @escaping @MainActor @Sendable () -> StoreOf<MachinesFeature>) -> SnapshotSurface {
        SnapshotSurface(id: "machines.\(id)", scenario: scenario, width: width, height: height) {
            AnyView(PaletteRoot { MachinesView(store: store()) }.environment(\.isStaticRender, true))
        }
    }

    @MainActor public static var surfaces: [SnapshotSurface] {
        let d = MachinesSamples.defaultMachine
        return MachineSheetSurfaces.surfaces + [
            surface("loading") { MachinesSamples.store(load: .loading, machines: [], selected: nil) },
            surface("list") { MachinesSamples.store(detail: MachinesSamples.detail(d)) },
            surface("list-selected-stopped") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work)) },
            surface("progress", store: { MachinesSamples.store(operations: ["staging": MachinesSamples.startingOperation], selected: "staging",
                                                               detail: MachinesSamples.detail(MachinesSamples.starting)) }),
            surface("row-error") { MachinesSamples.store(selected: "cluster", detail: MachinesSamples.detail(MachinesSamples.cluster),
                                                         rowErrors: ["cluster": "Cannot stop cluster: the VM did not answer"], toast: "Stop of cluster failed: the VM did not answer") },
            surface("empty", scenario: .empty) { MachinesSamples.store(machines: [], selected: nil) },
            // The engine before create (D-039): eligible, Apple Virtualization chosen, Krunkit missing, installing, not eligible, (i) open.
            surface("empty-krunkit", scenario: .empty) { MachinesSamples.emptyStore(.eligible) },
            surface("empty-vz-chosen", scenario: .empty) { MachinesSamples.emptyStore(.eligible, chosen: .vz) },
            surface("empty-krunkit-missing", scenario: .empty) { MachinesSamples.emptyStore(.krunkitMissing) },
            surface("empty-krunkit-installing", scenario: .empty) {
                MachinesSamples.emptyStore(.krunkitMissing, install: .init(lines: Array(EngineWords.sampleBrewLines.prefix(3))))
            },
            surface("empty-no-brew", scenario: .empty) { MachinesSamples.emptyStore(EngineCapability(missing: .krunkit, rosetta: true)) },
            surface("empty-not-eligible", scenario: .empty) { MachinesSamples.emptyStore(EngineCapability(missing: .macOS, rosetta: true)) },
            surface("creating-download", scenario: .empty) { MachinesSamples.creatingStore(step: .download) },
            surface("creating-vm", scenario: .empty) { MachinesSamples.creatingStore(step: .vm) },
            surface("creating-done-edge", scenario: .empty) { MachinesSamples.creatingStore(step: nil) },
            surface("creating-failed", scenario: .empty) { MachinesSamples.createFailedStore() },
            surface("placeholder-row") { MachinesSamples.store(operations: ["work": MachinesSamples.createOperation()], detail: MachinesSamples.detail(d)) },
            surface("use-for-docker") {
                var state = MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, dockerContextMachine: "default", selected: "default", detail: MachinesSamples.detail(d))
                state.useForDocker = "work"
                return Store(initialState: state) { MachinesFeature() }
            },
            // One machine, docker commands going to OrbStack: the banner names it, Not now and Use default (T9).
            surface("use-for-docker-orbstack") {
                var state = MachinesFeature.State(load: .loaded, machines: [d], dockerContextMachine: nil, selected: "default", detail: MachinesSamples.detail(d))
                state.useForDocker = "default"
                @Shared(.dockerTarget) var target: DockerTarget?
                $target.withLock { $0 = DockerTarget(contextName: "orbstack") }
                return Store(initialState: state) { MachinesFeature() }
            },
            // The Info row's Turn On… asks the one notice (T2).
            surface("kubernetes-notice") {
                var state = MachinesFeature.State(load: .loaded, machines: MachinesSamples.mixed, dockerContextMachine: "default", selected: "default", detail: MachinesSamples.detail(d))
                state.kubernetesNotice = KubernetesNotice(machine: "default", turningOn: true)
                return Store(initialState: state) { MachinesFeature() }
            },
            surface("restarting-kubernetes") { MachinesSamples.restartingStore() },
            surface("not-installed", scenario: .noColima) { MachinesSamples.store(load: .notInstalled, machines: [], selected: nil) },
            surface("error", scenario: .error) { MachinesSamples.store(load: .failed(DeskError(.commandFailed, "Colima did not answer", recovery: "Try again in a moment")), machines: [], selected: nil) },
            surface("delete-dialog") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work), deleting: .init(name: "work", withData: true)) },
            surface("many-rows-long-name") { MachinesSamples.store(machines: MachinesSamples.many(40), selected: MachinesSamples.longName.name, detail: MachinesSamples.detail(MachinesSamples.longName)) },
            surface("terminal") {
                MachinesSamples.store(detail: MachinesSamples.detail(d, tab: .terminal, picture: MachineTerminalPicture(state: .connected, lines: [
                    "Welcome to Ubuntu 24.04.3 LTS (colima default)", "", "colima:~$ uname -a", "Linux colima 6.8.0-79-generic aarch64 GNU/Linux", "colima:~$ "])))
            },
            surface("logs") {
                var detail = MachinesSamples.detail(d, tab: .logs)
                detail.logs = MachineLog.samples("default")
                return MachinesSamples.store(detail: detail)
            },
            surface("stats") { MachinesSamples.store(detail: MachinesSamples.statsDetail(d)) },
            // The machine's process under 1 GB reads MB (it read "0 GB"); the chart's "now" ends at the right edge.
            surface("stats-small-memory") { MachinesSamples.store(detail: MachinesSamples.statsDetail(d, memoryMB: 48)) },
            // No address (Krunkit with no network address): "–" with no copy button.
            surface("info-no-address") {
                var machine = d
                machine.address = nil
                var detail = MachinesSamples.detail(machine)
                detail.config?.networkAddress = false
                return MachinesSamples.store(machines: [machine] + MachinesSamples.mixed.dropFirst(), detail: detail)
            },
            surface("stats-stopped") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work, tab: .stats)) },
            surface("terminal-stopped") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work, tab: .terminal)) },
            surface("terminal-ended") {
                MachinesSamples.store(detail: MachinesSamples.detail(d, tab: .terminal, picture: MachineTerminalPicture(state: .exited(0), lines: ["colima:~$ exit", "logout"])))
            },
        ]
    }
}
