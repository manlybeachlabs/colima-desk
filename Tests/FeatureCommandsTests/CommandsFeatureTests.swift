import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import FeatureCommands

private let running = Machine(name: "default", status: .running, dockerSocket: "/tmp/colima/default/docker.sock")
private let work = Machine(name: "work", status: .stopped)

private func commands(_ groups: [CommandGroup]) -> [String: String] {
    Dictionary(uniqueKeysWithValues: groups.flatMap(\.items).map { ($0.id, $0.command) })
}

@MainActor
private func store(selected: String?, configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<CommandsFeature> {
    var state = CommandsFeature.State()
    state.$selected.withLock { $0 = selected }
    let store = TestStore(initialState: state) { CommandsFeature() } withDependencies: { configure(&$0) }
    store.exhaustivity = .off
    return store
}

@Test func CASE_MONITOR_14_defaultCommands() {
    let all = commands(CommandBuilder.groups(machine: running, config: MachineConfig()))
    #expect(all["docker-context"] == "docker context use colima")
    #expect(all["docker-host"] == "export DOCKER_HOST=unix:///tmp/colima/default/docker.sock")
    #expect(all["colima-ssh"] == "colima ssh")
    #expect(all["colima-stop"] == "colima stop")
    #expect(all["colima-restart"] == "colima restart")
    #expect(all["kube-context"] == nil)
}

@Test func CASE_MONITOR_15_namedMachine() {
    let all = commands(CommandBuilder.groups(machine: work, config: MachineConfig(name: "work", kubernetes: true)))
    #expect(all["docker-context"] == "docker context use colima-work")
    #expect(all["docker-host"] == "export DOCKER_HOST=unix://$HOME/.colima/work/docker.sock")
    #expect(all["colima-ssh"] == "colima ssh --profile work")
    #expect(all["colima-stop"] == "colima stop --profile work")
    #expect(all["kube-context"] == "kubectl config use-context colima-work")
    #expect(CommandBuilder.profileFlag("my machine") == " --profile 'my machine'")
}

@Test func CASE_MONITOR_16_startFlags() {
    #expect(CommandBuilder.start(MachineConfig()) == "colima start --cpus 2 --memory 2 --disk 100 --vm-type vz --runtime docker --mount-type virtiofs --activate=false")
    let full = MachineConfig(
        name: "work", cpus: 8, memoryGiB: 12.5, diskGiB: 200, rootDiskGiB: 40, vmType: .qemu, runtime: .containerd, arch: .x86_64, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1",
        vzRosetta: true, mounts: [MachineMount(location: "~/code", writable: true), MachineMount(location: "/Volumes/Shared Data")], mountType: .sshfs, networkAddress: true,
        dns: ["1.1.1.1"], env: ["B": "2", "A": "x y"], hostname: "builder", sshAgent: true, portForwarder: .grpc, activate: true)
    #expect(CommandBuilder.start(full) == "colima start --profile work --cpus 8 --memory 12.5 --disk 200 --root-disk 40 --vm-type qemu --runtime containerd --arch x86_64 --mount-type sshfs "
        + "--kubernetes --kubernetes-version v1.33.4+k3s1 --vz-rosetta --mount '~/code:w' --mount '/Volumes/Shared Data' --network-address --dns 1.1.1.1 --env 'A=x y' --env B=2 "
        + "--hostname builder --ssh-agent --port-forwarder grpc --activate")
    #expect(CommandBuilder.quote("it's") == "'it'\\''s'")
}

@Test func CASE_MONITOR_17_kubernetesGroup() {
    let off = CommandBuilder.groups(machine: running, config: MachineConfig()).first { $0.id == "kubernetes" }
    #expect(off?.items.isEmpty == true)
    #expect(off?.line == "Kubernetes is off on this machine.")
    let on = CommandBuilder.groups(machine: running, config: MachineConfig(kubernetes: true)).first { $0.id == "kubernetes" }
    #expect(on?.items.first?.command == "kubectl config use-context colima")
    let containerd = CommandBuilder.groups(machine: running, config: MachineConfig(runtime: .containerd)).first { $0.id == "docker" }
    #expect(containerd?.items.first?.command == "colima nerdctl -- ps")
}

@MainActor
@Test func CASE_MONITOR_18_copyCommand() async {
    let copied = LockIsolated<[String]>([])
    let store = store(selected: "default") { $0.hostClient.copy = { text in copied.withValue { $0.append(text) } } }
    await store.send(.copyTapped(id: "docker-context", command: "docker context use colima"))
    await store.receive(\.copyDone) { $0.copied = "docker-context" }
    #expect(copied.value == ["docker context use colima"])
}

@MainActor
@Test func CASE_MONITOR_19_commandStates() async {
    // No machine selected.
    let none = store(selected: nil)
    await none.send(.onAppear)
    #expect(none.state.phase == .noMachine)
    // A machine loads.
    let ok = store(selected: "default") {
        $0.machinesClient.details = { _ in running }
        $0.machinesClient.config = { _ in MachineConfig() }
    }
    await ok.send(.onAppear) { $0.phase = .loading }
    await ok.receive(\.loaded)
    #expect(ok.state.phase == .loaded)
    #expect(ok.state.groups.count == 3)
    // The selected machine changes: the commands change with it.
    await ok.send(.selectedMachineChanged("work"))
    await ok.receive(\.loaded)
    #expect(ok.state.machine?.name == "default")  // the stub answers with the same machine
    await ok.send(.selectedMachineChanged(nil))
    #expect(ok.state.phase == .noMachine)
    #expect(ok.state.groups.isEmpty)
    // The machine is gone.
    let gone = store(selected: "ghost") { $0.machinesClient.details = { throw DeskError.machineNotFound($0) }; $0.machinesClient.config = { _ in MachineConfig() } }
    await gone.send(.onAppear)
    await gone.receive(\.loadFailed)
    #expect(gone.state.phase == .failed(.machineNotFound("ghost")))
    // Colima is missing.
    let missing = store(selected: "default") { $0.machinesClient.details = { _ in throw DeskError.colimaNotInstalled }; $0.machinesClient.config = { _ in MachineConfig() } }
    await missing.send(.onAppear)
    await missing.receive(\.loadFailed)
    #expect(missing.state.phase == .notInstalled)
    await missing.send(.retryTapped)
    await missing.receive(\.loadFailed)
}

@MainActor
@Test func CASE_MONITOR_23_copyDockerContextFollowsTheSelectedMachine() {
    // Built from the selected machine alone: nothing needs to be loaded (the page may never have been opened), and a machine change counts at once.
    var state = CommandsFeature.State()
    #expect(state.copyDockerContextCommand == nil)
    state.$selected.withLock { $0 = "default" }
    #expect(state.copyDockerContextCommand == "docker context use colima")
    state.$selected.withLock { $0 = "work" }
    #expect(state.copyDockerContextCommand == "docker context use colima-work")
    #expect(state.groups.isEmpty)
}

@Test func CASE_MONITOR_24_copyDockerContextKeepsClearOfTheSystemShortcut() {
    let command = CommandsCommands.commands[0]
    // Option-Command-D hides and shows the Dock.
    #expect(!(command.key == "d" && Set(command.modifiers) == ["command", "option"]))
    #expect(command.modifiers.contains("command"))
}
