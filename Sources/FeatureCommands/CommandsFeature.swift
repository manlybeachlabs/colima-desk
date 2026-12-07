import ComposableArchitecture
import DeskKit

/// The Commands page: copyable terminal commands for the selected machine.
@Reducer
public struct CommandsFeature: Sendable {
    /// The toolbar subtitle after the shell's machine picker: the machine's state ("running", "stopped"); nil before it is read.
    public static func subtitle(_ state: State) -> String? {
        guard let machine = state.machine, state.phase == .loaded else { return nil }
        return machine.status.rawValue
    }

    public enum Phase: Equatable, Sendable {
        case noMachine
        case loading
        case loaded
        case failed(DeskError)
        case notInstalled
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var phase: Phase = .noMachine
        /// The machine whose commands show.
        public var machine: Machine?
        public var groups: [CommandGroup] = []
        /// The id of the command copied last.
        public var copied: String?
        @Shared(.selectedMachine) public var selected: String?
        /// Where docker commands in Terminal go (read by the shell).
        @Shared(.dockerTarget) public var dockerTarget: DockerTarget?
        /// The picked machine's engine (the stopped banner and its Start).
        @Shared(.engineState) public var engine: EngineState
        /// A "Use <machine> for docker" switch is running.
        public var switching = false
        /// The sentence of a failed switch or start.
        public var problem: String?
        /// Colima or the docker command gone after first run: "What Colima Desk needs" with Install with Homebrew, as first run (D-040).
        public var tools = ToolsChecklistFeature.State()

        public init() {}

        /// The page shows the tool list: Colima is not installed (the machine read says so, or the shell knows it with no machine picked).
        public var showsTools: Bool {
            if phase == .notInstalled || tools.readsMissing { return true }
            if phase == .noMachine, engine == .noColima { return true }
            return false
        }

        /// The "Get started" line (T2, M13): where docker commands go, against the machine on show. nil until the target is known, or for a
        /// machine without Docker.
        public var getStarted: GetStarted? {
            guard let machine, phase == .loaded, groups.contains(where: { $0.items.contains { $0.id == "docker-context" } }),
                  let target = dockerTarget, target.contextName != nil else { return nil }
            if target.uses(machine.name) { return machine.status == .running ? .inUse(machine.name) : .waiting(machine.name) }
            return .differs(target: target.words, machine: machine.name)
        }

        /// Item 5 (T7): apps that read /var/run/docker.sock directly skip docker's contexts; the DOCKER_HOST of the machine on show
        /// sends them to it. Never names the app behind that socket.
        public var socketLine: (sentence: String, value: String)? {
            guard let machine, phase == .loaded, groups.contains(where: { $0.items.contains { $0.id == "docker-host" } }) else { return nil }
            return ("Apps that read /var/run/docker.sock directly (some IDEs, Testcontainers) don't use Colima. To send them to \(machine.name), set:",
                    "DOCKER_HOST=unix://\(CommandBuilder.dockerSocket(machine))")
        }

        /// The groups on show: "Use this machine for Docker" only when docker commands go elsewhere (M13: never offered for the machine in use).
        public var visibleGroups: [CommandGroup] {
            switch getStarted { case .inUse?, .waiting?: break; default: return groups }
            return groups.map { group in
                var group = group
                group.items.removeAll { $0.id == "docker-context" }
                return group
            }
        }

        /// The banner over the commands when the machine on show is not running (EngineOffView's words).
        public var stoppedBanner: StoppedBanner? {
            guard let machine, phase == .loaded else { return nil }
            if engine.machine == machine.name {
                switch engine {
                case .running: return nil
                case .starting, .creating: return .starting(machine.name)
                case .startFailed: return .failed(machine.name)
                case .stopped: return .stopped(machine.name)
                default: break
                }
            }
            return machine.status == .running ? nil : (machine.status.isBusy ? .starting(machine.name) : .stopped(machine.name))
        }

        /// What the menu item "Copy Docker Context Command" copies: built from the selected machine, so it works on every page and is never
        /// the command of an earlier machine.
        public var copyDockerContextCommand: String? {
            selected.map { "docker context use \(CommandBuilder.contextName($0))" }
        }
    }

    /// Where docker commands go, against the machine on show.
    public enum GetStarted: Equatable, Sendable {
        /// "docker and docker compose in Terminal use default." (chip "In use")
        case inUse(String)
        /// "docker commands in Terminal use work, not default." [Use default for docker]
        case differs(target: String, machine: String)
        /// The machine on show is docker's target and is stopped: "default is stopped. docker commands wait for it." (T7)
        case waiting(String)

        public var sentence: String {
            switch self {
            case let .inUse(machine): "docker and docker compose in Terminal use \(machine)."
            case let .differs(target, machine) where target == DockerTargetWords.notColima: "docker commands in Terminal don't use Colima. Use \(machine) for them:"
            case let .differs(target, machine): "docker commands in Terminal use \(target), not \(machine)."
            case let .waiting(machine): DockerTarget.waitingSentence(machine: machine)
            }
        }
    }

    /// The machine on show is not running.
    public enum StoppedBanner: Equatable, Sendable {
        case stopped(String)
        case starting(String)
        case failed(String)

        public var sentence: String {
            switch self {
            case let .stopped(machine): "\(machine) is stopped. Start it to use these commands."
            case let .starting(machine): "Starting \(machine)…"
            case let .failed(machine): "\(machine) didn't start."
            }
        }

        public var button: String? {
            switch self {
            case let .stopped(machine): "Start \(machine)"
            case .starting: nil
            case .failed: "Try Again"
            }
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        /// "Use default for docker" in Get started.
        case useForDockerTapped
        case dockerSwitched(machine: String, Result<ContextSwitch, DeskError>)
        /// Start in the stopped banner (Start default, Try Again).
        case startTapped
        case startFinished(DeskError?)
        /// No machine: Create Default Machine and Customize… (EngineOffView).
        case createDefaultTapped
        case customizeTapped
        case createDefaultFinished(DeskError?)
        case selectedMachineChanged(String?)
        case loaded(Machine, MachineConfig)
        case loadFailed(DeskError)
        case retryTapped
        case copyTapped(id: String, command: String)
        case copyDone(id: String)
        /// The not-installed page's tool list.
        case tools(ToolsChecklistFeature.Action)
    }

    enum CancelID { case load }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.hostClient) var host
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.navigator) var navigator

    public init() {}

    public var body: some ReducerOf<Self> {
        Scope(state: \.tools, action: \.tools) { ToolsChecklistFeature() }
        Reduce { state, action in
            switch action {
            case .onAppear:
                // The tools too: docker gone after first run shows the same list as Colima gone.
                return .merge(load(state.selected, &state), .send(.tools(.onAppear)))
            case .retryTapped:
                return load(state.selected, &state)
            case let .selectedMachineChanged(name):
                guard name != state.machine?.name || state.phase != .loaded else { return .none }
                return load(name, &state)
            case let .loaded(machine, config):
                state.machine = machine
                state.groups = CommandBuilder.groups(machine: machine, config: config)
                state.phase = .loaded
                return .none
            case let .loadFailed(error):
                state.machine = nil
                state.groups = []
                state.phase = error.code == .colimaNotInstalled ? .notInstalled : .failed(error)
                return .none
            case let .copyTapped(id, command):
                return .run { [host] send in
                    await host.copy(command)
                    await send(.copyDone(id: id))
                }
            case let .copyDone(id):
                state.copied = id
                return .none
            case .useForDockerTapped:
                guard case let .differs(_, machine)? = state.getStarted, !state.switching else { return .none }
                state.switching = true
                state.problem = nil
                return .run { [contextClient] send in
                    do { await send(.dockerSwitched(machine: machine, .success(try await contextClient.useMachineContext(DockerContextNaming.contextName(of: machine))))) }
                    catch { await send(.dockerSwitched(machine: machine, .failure(.wrap(error)))) }
                }
            case let .dockerSwitched(machine, .success):
                state.switching = false
                state.$dockerTarget.withLock { $0 = DockerTarget(contextName: DockerContextNaming.contextName(of: machine)) }
                return .none
            case let .dockerSwitched(machine, .failure(error)):
                state.switching = false
                state.problem = "Couldn't make docker commands use \(machine). \(error.message)"
                return .none
            case .startTapped:
                guard let banner = state.stoppedBanner, banner.button != nil, let name = state.machine?.name else { return .none }
                state.problem = nil
                return .run { [machines] send in
                    do { try await machines.start(name); await send(.startFinished(nil)) }
                    catch { await send(.startFinished(.wrap(error))) }
                }
            case let .startFinished(error):
                // A failure shows through the engine state (didn't start); read the machine again either way.
                if let error { state.problem = error.message }
                return load(state.selected, &state, quiet: true)
            case .createDefaultTapped:
                return .run { [machines, host] send in
                    do { try await createDefaultMachine(machines: machines, host: host); await send(.createDefaultFinished(nil)) }
                    catch { await send(.createDefaultFinished(.wrap(error))) }
                }
            case .customizeTapped:
                return .run { [navigator] _ in navigator.open(NavigationRequest(page: .machines, selection: "new?name=\(DefaultMachine.name)")) }
            case let .createDefaultFinished(error):
                if let error { state.problem = error.message }
                return .none
            case .tools(.delegate(.ready)):
                // Everything is back: read the machine again (no machine yet: the shell's engine moves on to "No Colima machine yet").
                return load(state.selected, &state)
            case .tools:
                return .none
            }
        }
    }

    private func load(_ name: String?, _ state: inout State, quiet: Bool = false) -> Effect<Action> {
        guard let name else {
            state.phase = .noMachine
            state.machine = nil
            state.groups = []
            return .cancel(id: CancelID.load)
        }
        if !quiet || state.phase != .loaded { state.phase = .loading }
        return .run { [machines] send in
            do {
                async let machine = machines.details(name)
                async let config = machines.config(name)
                try await send(.loaded(machine, config))
            } catch {
                await send(.loadFailed(.wrap(error)))
            }
        }
        .cancellable(id: CancelID.load, cancelInFlight: true)
    }
}
