import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Fixed states of the page for snapshots and tests (an offscreen render runs no effects).
enum CommandsFixtures {
    static let running = Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: "/tmp/colima/default/docker.sock")
    static let stopped = Machine(name: "work", status: .stopped, cpus: 2, memoryBytes: 4 << 30, diskBytes: 60 << 30)

    static func loaded(_ machine: Machine, _ config: MachineConfig) -> CommandsFeature.State {
        var state = CommandsFeature.State()
        state.machine = machine
        state.groups = CommandBuilder.groups(machine: machine, config: config)
        state.phase = .loaded
        return state
    }

    static func defaultMachine() -> CommandsFeature.State { loaded(running, MachineConfig(name: "default", cpus: 4, memoryGiB: 8)) }
    static func stoppedMachine() -> CommandsFeature.State { loaded(stopped, MachineConfig(name: "work", cpus: 2, memoryGiB: 4, diskGiB: 60)) }
    static func kubernetes() -> CommandsFeature.State {
        loaded(running, MachineConfig(name: "default", cpus: 4, memoryGiB: 8, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1"))
    }
    static func containerd() -> CommandsFeature.State {
        loaded(stopped.with(status: .running), MachineConfig(name: "work", cpus: 2, memoryGiB: 4, runtime: .containerd))
    }
    static func longCommand() -> CommandsFeature.State {
        let config = MachineConfig(
            name: "a-profile-with-a-long-name", cpus: 8, memoryGiB: 12.5, diskGiB: 200, rootDiskGiB: 40, vmType: .vz, runtime: .docker, arch: .x86_64, kubernetes: true,
            kubernetesVersion: "v1.33.4+k3s1", vzRosetta: true, mounts: [MachineMount(location: "~/Projects", writable: true), MachineMount(location: "/Volumes/Shared Data")],
            networkAddress: true, dns: ["1.1.1.1", "9.9.9.9"], env: ["HTTP_PROXY": "http://proxy.example:3128", "NAME": "a b"], hostname: "builder", sshAgent: true, portForwarder: .grpc, activate: true)
        return loaded(Machine(name: config.name, status: .running, cpus: 8, memoryBytes: 12 << 30), config)
    }
    static func failed() -> CommandsFeature.State {
        var state = CommandsFeature.State()
        state.phase = .failed(DeskError(.commandFailed, "Colima did not answer", recovery: "Check that Colima runs, then try again"))
        return state
    }
    static func phase(_ phase: CommandsFeature.Phase) -> CommandsFeature.State {
        var state = CommandsFeature.State()
        state.phase = phase
        return state
    }
}

/// The snapshot surfaces of the Commands page (rendered by CastleUIRender), one per state.
public enum CommandsSurfaces {
    static func surface(_ name: String, scenario: Scenario = .busy20, state: @escaping @MainActor @Sendable () -> CommandsFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "commands.\(name)", scenario: scenario) {
            AnyView(PaletteRoot { CommandsView(store: Store(initialState: state()) { CommandsFeature() }) }.environment(\.isStaticRender, true))
        }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("loading") { CommandsFixtures.phase(.loading) },
        surface("no-machine", scenario: .empty) { CommandsFixtures.phase(.noMachine) },
        surface("default") { CommandsFixtures.defaultMachine() },
        surface("stopped", scenario: .allStopped) { CommandsFixtures.stoppedMachine() },
        surface("kubernetes", scenario: .k8sOn) { CommandsFixtures.kubernetes() },
        surface("containerd") { CommandsFixtures.containerd() },
        surface("long-command") { CommandsFixtures.longCommand() },
        surface("error", scenario: .error) { CommandsFixtures.failed() },
        surface("not-installed", scenario: .noColima) { CommandsFixtures.phase(.notInstalled) },
    ]
}

extension Machine {
    func with(status: MachineStatus) -> Machine {
        var copy = self
        copy.status = status
        return copy
    }
}
