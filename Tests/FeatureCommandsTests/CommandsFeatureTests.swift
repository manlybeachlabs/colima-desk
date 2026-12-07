import ComposableArchitecture
import ConcurrencyExtras
import CastleDesign
import DeskFakes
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

// MARK: machine-ux A2: Get started, where docker commands go, Start in place

@MainActor
private func loadedState(_ machine: Machine, target: String?, engine: EngineState = .unknown) -> CommandsFeature.State {
    var state = CommandsFeature.State()
    state.$selected.withLock { $0 = machine.name }
    state.$dockerTarget.withLock { $0 = target.map { DockerTarget(contextName: $0) } }
    state.$engine.withLock { $0 = engine }
    state.machine = machine
    state.groups = CommandBuilder.groups(machine: machine, config: MachineConfig(name: machine.name))
    state.phase = .loaded
    return state
}

/// M13, T2: docker's current context is the machine on show: "Get started" says so ("In use") and "Use this machine for Docker" is gone.
@MainActor
@Test func CASE_CMD_01_getStartedInUse() {
    let state = loadedState(running, target: "colima")
    #expect(state.getStarted == .inUse("default"))
    #expect(state.getStarted?.sentence == "docker and docker compose in Terminal use default.")
    #expect(!state.visibleGroups.flatMap(\.items).contains { $0.id == "docker-context" })
    #expect(state.groups.flatMap(\.items).contains { $0.id == "docker-context" })
    // Unknown target: no Get started, the item stays.
    let unknown = loadedState(running, target: nil)
    #expect(unknown.getStarted == nil && unknown.visibleGroups == unknown.groups)
}

/// M13, T6: docker goes elsewhere: the sentence names both, and Use switches the context to the machine on show.
@MainActor
@Test func CASE_CMD_02_getStartedDiffersAndUse() async {
    let other = Machine(name: "work", status: .running)
    let state = loadedState(other, target: "colima")
    #expect(state.getStarted == .differs(target: "default", machine: "work"))
    #expect(state.getStarted?.sentence == "docker commands in Terminal use default, not work.")
    #expect(loadedState(other, target: "desktop-linux").getStarted?.sentence == "docker commands in Terminal don't use Colima. Use work for them:")
    let used = LockIsolated([String]())
    let store = TestStore(initialState: state) { CommandsFeature() } withDependencies: {
        $0.contextClient.dockerContexts = { [DeskContext(name: "colima", endpoint: "unix:///a", isCurrent: true)] }
        $0.contextClient.useDocker = { name in used.withValue { $0.append(name) } }
        $0.contextClient.kubeContexts = { [] }
    }
    await store.send(.useForDockerTapped) { $0.switching = true }
    await store.receive(\.dockerSwitched) {
        $0.switching = false
        $0.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima-work") }
    }
    #expect(used.value == ["colima-work"])
    #expect(store.state.getStarted == .inUse("work"))
}

/// T12, M03: the machine on show is stopped: the banner says so with Start default, which starts it in place.
@MainActor
@Test func CASE_CMD_03_stoppedBannerStarts() async {
    let off = Machine(name: "default", status: .stopped)
    let state = loadedState(off, target: "colima", engine: .stopped(machine: "default", otherRunning: nil))
    #expect(state.stoppedBanner == .stopped("default"))
    #expect(state.stoppedBanner?.sentence == "default is stopped. Start it to use these commands.")
    #expect(state.stoppedBanner?.button == "Start default")
    let started = LockIsolated([String]())
    let store = TestStore(initialState: state) { CommandsFeature() } withDependencies: {
        $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
        $0.machinesClient.details = { _ in Machine(name: "default", status: .running) }
        $0.machinesClient.config = { _ in MachineConfig() }
    }
    store.exhaustivity = .off
    await store.send(.startTapped)
    await store.receive(\.startFinished)
    await store.receive(\.loaded)
    #expect(started.value == ["default"])
    // Starting: the words, no button.
    let starting = loadedState(off, target: "colima", engine: .starting(machine: "default", progress: OperationProgress(DeskOperation(kind: .start, machine: "default", state: .running, started: .distantPast), now: .distantPast)))
    #expect(starting.stoppedBanner == .starting("default") && starting.stoppedBanner?.button == nil)
    #expect(loadedState(running, target: "colima", engine: .running(machine: "default")).stoppedBanner == nil)
}

/// Colima or the docker command gone after first run (D-040): Commands shows first run's list (Install with Homebrew), with no machine picked
/// too; when they are back the page reads again. Docker gone alone shows it as well.
@MainActor @Test func CASE_CMD_04_notInstalledShowsToolList() async {
    let world = World(scenario: .noColima, delay: .zero, tick: .milliseconds(10))
    let s = store(selected: "default") { world.clients.install(into: &$0) }
    await s.send(.onAppear)
    // The machine read and the tools read run side by side (either may land first).
    await s.skipReceivedActions(strict: false)
    #expect(s.state.phase == .notInstalled)
    #expect(s.state.showsTools)
    #expect(s.state.tools.row(.colima) == .missing)
    let model = ToolChecklistModel.page(s.state.tools)
    #expect(model.installTitle == "Install with Homebrew")
    #expect(model.rows.map(\.id).prefix(2) == ["colima", "docker"])
    await s.send(.tools(.installTapped))
    await s.receive(\.tools.installEnded, timeout: .seconds(5))
    await s.receive(\.tools.delegate, timeout: .seconds(5))
    #expect(!s.state.tools.readsMissing)
    await s.skipInFlightEffects(strict: false)

    // No machine picked and the shell knows Colima is gone: the list, not "No Colima machine yet".
    var noMachine = CommandsFeature.State()
    noMachine.$engine.withLock { $0 = .noColima }
    #expect(noMachine.showsTools)

    // The docker command gone alone (Colima there): the list too.
    var dockerGone = CommandsFeature.State()
    dockerGone.tools.tools = ToolReport(found: [.colima: ToolReport.Found(path: "/opt/homebrew/bin/colima")], brewPath: "/opt/homebrew/bin/brew")
    #expect(dockerGone.showsTools)
    #expect(dockerGone.tools.toolsToInstall == [.docker])
}

/// Commands draws the one toolbar row (POL-06): the subtitle after the shell's picker is the machine's state alone ("running"), never the
/// name again; nothing before the machine is read.
@Test func CASE_CMD_05_toolbarSubtitleAfterPicker() {
    var state = CommandsFeature.State()
    #expect(CommandsFeature.subtitle(state) == nil)
    state.machine = running
    state.phase = .loaded
    #expect(CommandsFeature.subtitle(state) == "running")
    state.machine = work
    #expect(CommandsFeature.subtitle(state) == "stopped")
}

/// CASE-DTGT-16 (T7): the chosen machine stopped reads "default is stopped. docker commands wait for it." (no Use offer); a context that is
/// not Colima's is never named; item 5's line gives the machine's DOCKER_HOST and names no app.
@MainActor
@Test func CASE_DTGT_16_commandsWaitingAndSocketLine() {
    let off = Machine(name: "default", status: .stopped)
    let waiting = loadedState(off, target: "colima")
    #expect(waiting.getStarted == .waiting("default"))
    #expect(waiting.getStarted?.sentence == "default is stopped. docker commands wait for it.")
    #expect(!waiting.visibleGroups.contains { $0.items.contains { $0.id == "docker-context" } })
    let other = loadedState(Machine(name: "default", status: .running, dockerSocket: "/tmp/dk-x/default/docker.sock"), target: "orbstack")
    #expect(other.getStarted?.sentence == "docker commands in Terminal don't use Colima. Use default for them:")
    let line = other.socketLine
    #expect(line?.value == "DOCKER_HOST=unix:///tmp/dk-x/default/docker.sock")
    #expect(line?.sentence.hasPrefix("Apps that read /var/run/docker.sock directly") == true)
    for text in [line?.sentence ?? "", other.getStarted?.sentence ?? ""] { #expect(!text.contains("OrbStack") && !text.contains("Docker Desktop")) }
}
