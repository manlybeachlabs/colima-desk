import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import SwiftUI

/// Sample states of the Machines page, as plain values (the snapshot surfaces and the tests use them).
public enum MachinesSamples {
    public static let gib: Int64 = 1 << 30

    public static let defaultMachine = Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 * gib, diskBytes: 100 * gib, kubernetes: false,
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

    public static func detail(_ machine: Machine, tab: MachineDetailFeature.Tab = .info, phase: MachineDetailFeature.TerminalPhase = .idle, transcript: String = "") -> MachineDetailFeature.State {
        var state = MachineDetailFeature.State(machine: machine, tab: tab)
        var config = Self.config
        config.name = machine.name
        state.config = config
        if machine.status == .running {
            state.usage = usage
            state.engine = engine
        }
        state.phase = phase
        state.transcript = transcript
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
}

/// The snapshot surfaces of the Machines page (rendered by CastleUIRender), one per state.
public enum MachinesSurfaces {
    @MainActor
    private static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 1040, height: Double = 680, store: @escaping @MainActor @Sendable () -> StoreOf<MachinesFeature>) -> SnapshotSurface {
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
            surface("not-installed", scenario: .noColima) { MachinesSamples.store(load: .notInstalled, machines: [], selected: nil) },
            surface("error", scenario: .error) { MachinesSamples.store(load: .failed(DeskError(.commandFailed, "Colima did not answer", recovery: "Try again in a moment")), machines: [], selected: nil) },
            surface("delete-dialog") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work), deleting: .init(name: "work", withData: true)) },
            surface("many-rows-long-name") { MachinesSamples.store(machines: MachinesSamples.many(40), selected: MachinesSamples.longName.name, detail: MachinesSamples.detail(MachinesSamples.longName)) },
            surface("terminal") {
                MachinesSamples.store(detail: MachinesSamples.detail(d, tab: .terminal, phase: .connected,
                                                                    transcript: "Welcome to Ubuntu 24.04.3 LTS (colima default)\ncolima:~$ uname -a\nLinux colima 6.8.0-79-generic aarch64 GNU/Linux\ncolima:~$ "))
            },
            surface("terminal-stopped") { MachinesSamples.store(selected: "work", detail: MachinesSamples.detail(MachinesSamples.work, tab: .terminal)) },
            surface("terminal-ended") { MachinesSamples.store(detail: MachinesSamples.detail(d, tab: .terminal, phase: .ended(exitCode: 0), transcript: "colima:~$ exit\n")) },
        ]
    }
}
