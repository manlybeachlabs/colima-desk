import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// First run: the tools Colima Desk needs must be installed (D-040: Colima, the docker command, Krunkit on Macs that can use it, one
/// Install with Homebrew), a machine must exist and the Docker context must point at Colima.
/// The screen shows the first step that is not done; every step has one button.
@Reducer
public struct FirstRunFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Load: Equatable, Sendable {
            case loading
            case loaded
            case failed(DeskError)
        }

        public enum Step: Equatable, Sendable, CaseIterable {
            case colima, machine, docker
        }

        public var load: Load = .loading
        public var settings = DeskSettings()
        public var colimaPath: String?
        public var machines: [String] = []
        public var contexts: [DeskContext] = []
        public var isChecking = false
        public var toast: String?
        /// The person finished first run (the shell then shows the app).
        public var isFinished = false
        /// Create Default Machine runs here, with its progress in place (no trip to Machines, D-037).
        public var isCreating = false
        public var createOperation: DeskOperation?
        public var createError: DeskError?
        public var now: Date?
        /// The Mac's memory (the recommended machine's caption).
        public var hostMemoryBytes: UInt64 = 16 << 30
        /// The engine of Create Default Machine, its line and Install Krunkit (D-039; the same as the empty Machines page).
        public var engine = DefaultEngineFeature.State()
        /// The tools Colima Desk needs (D-040); nil until read.
        public var tools: ToolReport?
        /// Install with Homebrew: each tool's state, Homebrew's lines; nil before the first press.
        public var toolInstall: ToolInstall?
        /// Show Output: the full Homebrew log.
        public var showsToolOutput = false
        /// The command last copied (its Copy button says Copied).
        public var copiedCommand: String?

        public init() {}

        public func isDone(_ step: Step) -> Bool {
            switch step {
            case .colima: colimaPath != nil || settings.colimaPath != nil
            case .machine: !machines.isEmpty
            case .docker: contexts.first(where: \.isCurrent).flatMap { DockerContextNaming.machine(of: $0.name) } != nil
            }
        }

        /// Where docker commands go now.
        public var dockerTarget: DockerTarget { DockerTarget(contextName: contexts.first(where: \.isCurrent)?.name) }

        /// The machine step's line: "None yet." or "default is running."
        public var machineLine: String {
            guard let first = machines.first else { return "None yet." }
            return machines.count == 1 ? "\(first) is ready." : "\(machines.joined(separator: ", ")) are ready."
        }

        /// The docker commands step's line: where they go, in words (never a raw context name).
        public var dockerLine: String {
            let target = dockerTarget
            if let machine = target.machine { return "They go to \(machine)." }
            guard target.contextName != nil else { return "They go nowhere yet." }
            if target.words == "Docker Desktop" || target.words == "OrbStack" { return "They go to \(target.words), not Colima." }
            return "They go to another Docker app, not Colima."
        }

        /// The progress of Create Default Machine.
        public var createProgress: OperationProgress? { createOperation.map { OperationProgress($0, now: now ?? $0.started) } }

        /// The steps of Create Default Machine as rows (words §5).
        public var createSteps: (rows: [StepRow], line: String?, fraction: Double?, total: String) {
            let start = now ?? Date(timeIntervalSince1970: 0)
            var op = createOperation ?? DeskOperation(kind: .create, machine: DefaultMachine.name, state: .running, started: start)
            if op.steps.isEmpty { op.steps = .plan(.create, activate: true) }
            let progress = OperationProgress(op, now: now ?? op.started)
            let downloading = progress.current?.step == .download
            let rows = progress.steps.map { step -> StepRow in
                let title: String = switch step.status {
                case .waiting, .failed: step.step.title
                case .running: downloading && progress.fraction != nil
                    ? "\(step.step.runningTitle) \(Int(((progress.fraction ?? 0) * 100).rounded()))%" : step.step.runningTitle
                case .done: step.step.doneTitle(machine: DefaultMachine.name)
                }
                let elapsed = step.started.map { ElapsedText.format((step.finished ?? now ?? $0).timeIntervalSince($0)) }
                return StepRow(title: title, status: StepRow.Status(rawValue: step.status.rawValue) ?? .waiting, elapsed: step.status == .waiting ? nil : elapsed)
            }
            return (rows, progress.lastLine, downloading ? progress.fraction : nil, progress.footer)
        }

        /// The first step not done; nil when all are.
        public var currentStep: Step? { Step.allCases.first { !isDone($0) } }

        /// The machine whose Docker context the switch uses: the default machine, else the first.
        public var contextMachine: String? {
            if let name = settings.defaultMachine, machines.contains(name) { return name }
            return machines.first
        }
    }

    public struct Snapshot: Equatable, Sendable {
        public var settings: DeskSettings
        public var colimaPath: String?
        public var machines: [String]
        public var contexts: [DeskContext]
        public var hostMemoryBytes: UInt64
        public var tools: ToolReport?
        public init(settings: DeskSettings, colimaPath: String?, machines: [String], contexts: [DeskContext], hostMemoryBytes: UInt64 = 16 << 30,
                    tools: ToolReport? = nil) {
            self.settings = settings; self.colimaPath = colimaPath; self.machines = machines; self.contexts = contexts
            self.hostMemoryBytes = hostMemoryBytes; self.tools = tools
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case checkAgain
        case loaded(Snapshot)
        case loadFailed(DeskError)
        case createDefaultMachine
        case customizeTapped
        case createOperationUpdated(DeskOperation)
        case createFinished(DeskError?)
        case tick(Date)
        case switchToColima
        case contextsLoaded([DeskContext], ContextSwitch)
        case switchFailed(DeskError)
        case finish
        case finishFailed(DeskError)
        case toastCleared
        /// The create step's engine line (D-039).
        case engine(DefaultEngineFeature.Action)
        /// The tools step (D-040): Install with Homebrew (also Try Again), one tool's start, lines and end, the run's end, Cancel.
        case toolsInstallTapped
        case toolStarted(DeskTool)
        case toolLine(DeskTool, String)
        case toolFinished(DeskTool, String?)
        case toolsInstallEnded
        case toolsCancelTapped
        case toolsOutputToggled
        case copyCommandTapped(String)
        /// Krunkit's row: "Use Apple Virtualization instead" (drops it from the install) and back.
        case toolsUseVZTapped
        case toolsUseKrunkitTapped
    }

    private enum CancelID { case toast, createWatch, tick, toolInstall }

    @Dependency(\.settingsClient) var settingsClient
    @Dependency(\.systemClient) var systemClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.contextClient) var contextClient
    @Dependency(\.navigator) var navigator
    @Dependency(\.continuousClock) var clock
    @Dependency(\.operationsClient) var operationsClient
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.date) var date
    @Dependency(\.engineClient) var engines

    public init() {}

    /// The Machines page opens the new machine sheet when it is asked for this selection.
    public static let newMachineSelection = "new"
    /// Customize…: the New Machine sheet with the name "default" filled in.
    public static let customizeSelection = "new?name=default"

    public var body: some ReducerOf<Self> {
        Scope(state: \.engine, action: \.engine) { DefaultEngineFeature() }
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.load == .loading else { return .none }
                return load()
            case .checkAgain:
                state.isChecking = true
                return load()
            case let .loaded(snapshot):
                state.load = .loaded
                state.isChecking = false
                state.settings = snapshot.settings
                state.colimaPath = snapshot.colimaPath
                state.machines = snapshot.machines
                state.contexts = snapshot.contexts
                state.hostMemoryBytes = snapshot.hostMemoryBytes
                state.tools = snapshot.tools
                return .none
            case let .loadFailed(error):
                state.load = .failed(error)
                state.isChecking = false
                return .none
            case .createDefaultMachine:
                // One click, recommended settings, progress in place; the first machine becomes docker's target (D-037).
                guard !state.isCreating, state.machines.isEmpty, !state.engine.blocked else { return .none }
                // The engine the line shows (a "Use Apple Virtualization instead" holds); not read yet: the Mac's default (D-039).
                let chosen = state.engine.capability == nil ? nil : state.engine.config(hostMemoryBytes: state.hostMemoryBytes, activate: true)
                state.isCreating = true
                state.createError = nil
                state.createOperation = nil
                state.now = date.now
                return .merge(
                    .run { send in
                        for await list in operationsClient.updates() {
                            if let op = list.last(where: { $0.kind == .create && $0.machine == DefaultMachine.name }) { await send(.createOperationUpdated(op)) }
                        }
                    }.cancellable(id: CancelID.createWatch, cancelInFlight: true),
                    .run { send in
                        for await _ in clock.timer(interval: .seconds(1)) { await send(.tick(date.now)) }
                    }.cancellable(id: CancelID.tick, cancelInFlight: true),
                    .run { send in
                        do {
                            if let chosen { try await machinesClient.create(chosen) } else { try await DefaultMachine.create(machines: machinesClient, host: hostClient) }
                            await send(.createFinished(nil))
                        } catch {
                            await send(.createFinished(.wrap(error)))
                        }
                    })
            case .customizeTapped:
                return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: Self.customizeSelection)) }
            case let .createOperationUpdated(op):
                guard state.isCreating else { return .none }
                state.createOperation = op
                return .none
            case let .tick(now):
                state.now = now
                return .none
            case let .createFinished(error):
                state.isCreating = false
                state.createError = error?.code == .cancelled ? nil : error
                return .merge(.cancel(id: CancelID.createWatch), .cancel(id: CancelID.tick), load(),
                              error == nil ? showToast(&state, "default is ready. docker commands now use it.") : .none)
            case .switchToColima:
                guard let machine = state.contextMachine else { return .none }
                let name = DockerContextNaming.contextName(of: machine)
                return .run { send in
                    do {
                        let result = try await contextClient.useMachineContext(name)
                        await send(.contextsLoaded(try await contextClient.dockerContexts(), result))
                    } catch { await send(.switchFailed(.wrap(error))) }
                }
            case let .contextsLoaded(contexts, result):
                state.contexts = contexts
                return showToast(&state, result.sentence)
            case let .switchFailed(error):
                return showToast(&state, "Could not switch the Docker context: \(error.message)")
            case .finish:
                var settings = state.settings
                settings.firstRunDone = true
                state.settings = settings
                state.isFinished = true
                return .run { [settings] send in
                    do { try await settingsClient.save(settings) } catch { await send(.finishFailed(.wrap(error))) }
                }
            case let .finishFailed(error):
                state.isFinished = false
                state.settings.firstRunDone = false
                return showToast(&state, "Could not save: \(error.message)")
            case .toastCleared:
                state.toast = nil
                return .none
            case .engine:
                return .none
            case .toolsInstallTapped:
                guard state.canInstallTools else { return .none }
                let queue = state.toolsToInstall
                var install = ToolInstall(queue: queue)
                // Try Again: the others keep their state (an installed row stays installed).
                if let previous = state.toolInstall {
                    for (tool, status) in previous.status where !queue.contains(tool) { install.status[tool] = status }
                    install.log = previous.log
                }
                state.toolInstall = install
                state.showsToolOutput = state.showsToolOutput && !install.log.isEmpty
                return .run { send in
                    // One formula per brew call, so the failed tool is known; a failure does not stop the others.
                    for tool in queue {
                        await send(.toolStarted(tool))
                        do {
                            for try await line in engines.installTool(tool) { await send(.toolLine(tool, line)) }
                            if Task.isCancelled { return }
                            await send(.toolFinished(tool, nil))
                        } catch {
                            if Task.isCancelled { return }
                            await send(.toolFinished(tool, (error as? DeskError)?.message ?? error.localizedDescription))
                        }
                    }
                    await send(.toolsInstallEnded)
                }
                .cancellable(id: CancelID.toolInstall, cancelInFlight: true)
            case let .toolStarted(tool):
                state.toolInstall?.status[tool] = .installing
                state.toolInstall?.log.append("$ brew install \(tool.formula)")
                return .none
            case let .toolLine(tool, line):
                state.toolInstall?.lastLine[tool] = line
                state.toolInstall?.log.append(line)
                return .none
            case let .toolFinished(tool, error):
                state.toolInstall?.status[tool] = error == nil ? .installed : .failed
                state.toolInstall?.errors[tool] = error
                return .none
            case .toolsInstallEnded:
                state.toolInstall?.running = false
                // Read everything again; with Colima there, first run goes straight on to the machine step. The engine is read again too
                // (a new Krunkit makes the Mac eligible).
                return .merge(load(), .send(.engine(.load(refresh: true))))
            case .toolsCancelTapped:
                guard var install = state.toolInstall, install.running else { return .none }
                install.running = false
                for (tool, status) in install.status where status == .installing || status == .waiting { install.status[tool] = nil }
                install.log.append("Cancelled.")
                state.toolInstall = install
                return .merge(.cancel(id: CancelID.toolInstall), load())
            case .toolsOutputToggled:
                state.showsToolOutput.toggle()
                return .none
            case let .copyCommandTapped(command):
                state.copiedCommand = command
                return .run { _ in await hostClient.copy(command) }
            case .toolsUseVZTapped:
                guard !state.isInstallingTools else { return .none }
                return .send(.engine(.useVZTapped))
            case .toolsUseKrunkitTapped:
                guard !state.isInstallingTools else { return .none }
                return .send(.engine(.useKrunkitTapped))
            }
        }
    }

    private func load() -> Effect<Action> {
        .run { send in
            do {
                let settings = try await settingsClient.load()
                let path = (try? await systemClient.colimaPath()) ?? nil
                let machines = (try? await machinesClient.list().map(\.name)) ?? []
                let contexts = (try? await contextClient.dockerContexts()) ?? []
                let tools = await engines.tools()
                await send(.loaded(Snapshot(settings: settings, colimaPath: path, machines: machines, contexts: contexts,
                                            hostMemoryBytes: hostClient.memoryBytes(), tools: tools)))
            } catch {
                await send(.loadFailed(.wrap(error)))
            }
        }
    }

    private func showToast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.toastCleared)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}

