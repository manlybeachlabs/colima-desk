import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The New Container sheet (r5 §5.2): image with Docker Hub suggestions, platform, name, Remove after stop, restart policy, ports (filled from
/// the image), environment, volumes, payload, privileged; Create or Create & Start. Pulls first when the machine lacks the image; a start that
/// fails after the create keeps the sheet with Close / Try Again. The parent selects the new row and shows the toast on `.finished`.
@Reducer
public struct NewContainerFeature: Sendable {
    public struct PortRow: Equatable, Identifiable, Sendable {
        public var id: UUID
        public var host: String
        public var container: String
        public var proto: String
        public init(id: UUID, host: String = "", container: String = "", proto: String = "tcp") {
            self.id = id; self.host = host; self.container = container; self.proto = proto
        }
    }

    public struct EnvRow: Equatable, Identifiable, Sendable {
        public var id: UUID
        public var key: String
        public var value: String
        public init(id: UUID, key: String = "", value: String = "") { self.id = id; self.key = key; self.value = value }
        var isBlank: Bool { key.isEmpty && value.isEmpty }
    }

    public struct VolumeRow: Equatable, Identifiable, Sendable {
        public var id: UUID
        /// A volume name or a Mac folder (absolute path).
        public var source: String
        /// The path in the container.
        public var target: String
        public init(id: UUID, source: String = "", target: String = "") { self.id = id; self.source = source; self.target = target }
        var isBlank: Bool { source.isEmpty && target.isEmpty }
    }

    /// What the sheet is doing.
    public enum Phase: Equatable, Sendable {
        case editing
        /// Pulling (bytes summed over layers), creating or starting.
        case pulling(current: Int64, total: Int64)
        case creating
        case starting(containerID: String)
        /// Created, but the start failed: Close keeps the container, Try Again starts it again.
        case startFailed(containerID: String, message: String)

        public var isWorking: Bool {
            switch self {
            case .pulling, .creating, .starting: true
            case .editing, .startFailed: false
            }
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public static let platforms = [NewContainerText.platformAuto] + ContainerCreateSpec.platforms
        public static let restartPolicies = ContainerCreateSpec.restartPolicies
        public static let protocols = ["tcp", "udp"]

        public var machine: String
        public var image: String
        public var platformIndex = 0
        public var name = ""
        public var autoRemove = false
        public var restartIndex = 0
        public var ports: IdentifiedArrayOf<PortRow> = []
        public var env: IdentifiedArrayOf<EnvRow> = []
        public var volumes: IdentifiedArrayOf<VolumeRow> = []
        public var command = ""
        public var entrypoint = ""
        public var workingDir = ""
        public var privileged = false

        public var phase: Phase = .editing
        /// The engine's 409 in product words, under Name.
        public var nameTaken: String?
        public var failure: DeskError?
        public var suggestions: [HubImage] = []
        /// Ports were edited by hand: a new image no longer replaces them with its exposed ports.
        public var portsEdited = false
        /// Create & Start (true) or Create (false) of the run in progress.
        public var startsAfterCreate = true
        /// Bytes per layer of the pull in progress.
        var layers: [String: Progress] = [:]
        /// Whether the picked machine's Docker is on (the shell keeps it); `.unknown` counts as on so the fields show.
        @Shared(.engineState) public var engine

        struct Progress: Equatable, Sendable { var current: Int64; var total: Int64 }

        public init(machine: String, image: String? = nil) {
            self.machine = machine
            self.image = image ?? ""
        }

        // MARK: Derived

        public var trimmedImage: String { image.trimmingCharacters(in: .whitespaces) }
        public var trimmedName: String { name.trimmingCharacters(in: .whitespaces) }
        public var imageProblem: String? { NewContainerText.imageProblem(image) }
        public var nameProblem: String? { NewContainerText.nameProblem(trimmedName) ?? nameTaken }
        public var platform: String? { platformIndex == 0 ? nil : Self.platforms[min(platformIndex, Self.platforms.count - 1)] }
        /// Remove after stop turns the restart policy off (Docker refuses both).
        public var restartPolicy: String { autoRemove ? "no" : Self.restartPolicies[min(max(restartIndex, 0), Self.restartPolicies.count - 1)] }
        public var restartEnabled: Bool { !autoRemove }

        /// One sentence per port row that is wrong, keyed by row.
        public var portProblems: [UUID: String] {
            var problems: [UUID: String] = [:]
            var seen: Set<String> = []
            for row in ports {
                guard let host = Int(row.host), (1...65535).contains(host), let container = Int(row.container), (1...65535).contains(container) else {
                    problems[row.id] = "Ports are numbers from 1 to 65535"
                    continue
                }
                let key = "\(host)/\(row.proto)"
                if seen.contains(key) { problems[row.id] = "Host port \(host) is used twice" }
                seen.insert(key)
            }
            return problems
        }

        public var envProblems: [UUID: String] {
            var problems: [UUID: String] = [:]
            for row in env where !row.isBlank { if let problem = NewContainerText.envKeyProblem(row.key) { problems[row.id] = problem } }
            return problems
        }

        public var volumeProblems: [UUID: String] {
            var problems: [UUID: String] = [:]
            for row in volumes where !row.isBlank {
                if row.source.trimmingCharacters(in: .whitespaces).isEmpty { problems[row.id] = "Add a volume name or a Mac folder" }
                else if !row.target.hasPrefix("/") { problems[row.id] = "The path in the container starts with /" }
            }
            return problems
        }

        public var workingDirProblem: String? {
            let dir = workingDir.trimmingCharacters(in: .whitespaces)
            return dir.isEmpty || dir.hasPrefix("/") ? nil : "The working directory starts with /"
        }

        /// Create and Create & Start are on once the image passes and no row is wrong.
        public var canCreate: Bool {
            !trimmedImage.isEmpty && imageProblem == nil && nameProblem == nil && portProblems.isEmpty && envProblems.isEmpty && volumeProblems.isEmpty
                && workingDirProblem == nil && phase == .editing
        }

        /// What Create sends.
        public var spec: ContainerCreateSpec {
            ContainerCreateSpec(
                image: trimmedImage, platform: platform, name: trimmedName.isEmpty ? nil : trimmedName, autoRemove: autoRemove, restartPolicy: restartPolicy,
                ports: ports.compactMap { row in
                    guard let host = Int(row.host), let container = Int(row.container) else { return nil }
                    return ContainerCreateSpec.PortMapping(hostPort: host, containerPort: container, proto: row.proto)
                },
                env: env.filter { !$0.isBlank }.map { "\($0.key)=\($0.value)" },
                binds: volumes.filter { !$0.isBlank }.map { ContainerCreateSpec.Bind(source: $0.source.trimmingCharacters(in: .whitespaces), target: $0.target) },
                cmd: NewContainerText.shellSplit(command), entrypoint: NewContainerText.shellSplit(entrypoint),
                workingDir: workingDir.trimmingCharacters(in: .whitespaces).isEmpty ? nil : workingDir.trimmingCharacters(in: .whitespaces),
                privileged: privileged)
        }

        /// The working line in the footer: "Pulling postgres:17 · 34 of 120 MB", "Creating…", "Starting…".
        public var stepText: String? {
            switch phase {
            case let .pulling(current, total): NewContainerText.pulling(trimmedImage, current: current, total: total)
            case .creating: "Creating…"
            case .starting: "Starting…"
            case .editing, .startFailed: nil
            }
        }

        /// The engine-off state to show instead of the fields, when this sheet's machine is not running (T12): Start in place.
        public var engineOff: EngineOffKind? {
            guard engine.machine == machine else { return nil }
            switch engine {
            case let .stopped(name, other): return .stopped(machine: name, otherRunning: other)
            case let .starting(name, progress): return .starting(machine: name, step: progress.current?.step.runningTitle, elapsed: nil)
            case let .creating(name, progress): return .creating(machine: name, step: progress.current?.step.runningTitle, elapsed: nil)
            case let .startFailed(name, progress): return .failed(machine: name, message: progress.error?.message ?? "")
            case .unknown, .noColima, .noMachine, .running, .unavailable: return nil
            }
        }

        /// The name the toast and the failure line use: the typed one, else the image.
        public var displayName: String { trimmedName.isEmpty ? trimmedImage : trimmedName }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case startMachineTapped
        case imageChanged(String)
        case suggestionPicked(String)
        case suggestionsLoaded(String, [HubImage])
        case exposedPortsLoaded(String, [ContainerCreateSpec.PortMapping])
        case platformSelected(Int)
        case nameChanged(String)
        case autoRemoveChanged(Bool)
        case restartSelected(Int)
        case addPortTapped
        case portHostChanged(UUID, String)
        case portContainerChanged(UUID, String)
        case portProtoChanged(UUID, String)
        case removePortTapped(UUID)
        case addVariableTapped
        case envKeyChanged(UUID, String)
        case envValueChanged(UUID, String)
        case removeVariableTapped(UUID)
        case addVolumeTapped
        case volumeSourceChanged(UUID, String)
        case volumeTargetChanged(UUID, String)
        case removeVolumeTapped(UUID)
        case commandChanged(String)
        case entrypointChanged(String)
        case workingDirChanged(String)
        case privilegedChanged(Bool)
        case createTapped
        case createAndStartTapped
        case createStep(ContainerCreateStep)
        case createFailed(DeskError)
        case startFinished(containerID: String, DeskError?)
        case tryAgainTapped
        case closeTapped
        case cancelTapped
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            /// The container exists: select its row; `started` says which toast ("Started web" and the Logs tab, or "Created web").
            case finished(containerID: String, started: Bool)
        }
    }

    enum CancelID: Hashable { case ports, create }

    @Dependency(\.containersClient) var containersClient
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.imagesClient) var imagesClient
    @Dependency(\.continuousClock) var clock
    @Dependency(\.uuid) var uuid
    @Dependency(\.dismiss) var dismiss

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                return state.trimmedImage.isEmpty ? .none : lookUp(&state, search: false)

            case .startMachineTapped:
                let machine = state.machine
                // The shell's engine state follows the start (starting, then running or failed); the sheet shows the fields once it runs.
                return .run { [machinesClient] _ in try? await machinesClient.start(machine) }

            case let .imageChanged(text):
                state.image = text
                state.failure = nil
                return lookUp(&state, search: true)

            case let .suggestionPicked(name):
                state.image = name
                state.suggestions = []
                return lookUp(&state, search: false)

            case let .suggestionsLoaded(term, found):
                guard term == state.trimmedImage else { return .none }
                state.suggestions = found.filter { $0.name != term }
                return .none

            case let .exposedPortsLoaded(image, mappings):
                guard image == state.trimmedImage, !state.portsEdited else { return .none }
                state.ports = IdentifiedArray(uniqueElements: mappings.map { PortRow(id: uuid(), host: String($0.hostPort), container: String($0.containerPort), proto: $0.proto) })
                return .none

            case let .platformSelected(index):
                state.platformIndex = index
                return .none
            case let .nameChanged(name):
                state.name = name
                state.nameTaken = nil
                return .none
            case let .autoRemoveChanged(on):
                state.autoRemove = on
                return .none
            case let .restartSelected(index):
                state.restartIndex = index
                return .none

            case .addPortTapped:
                state.portsEdited = true
                state.ports.append(PortRow(id: uuid()))
                return .none
            case let .portHostChanged(id, text):
                state.portsEdited = true
                state.ports[id: id]?.host = text.filter(\.isNumber)
                return .none
            case let .portContainerChanged(id, text):
                state.portsEdited = true
                state.ports[id: id]?.container = text.filter(\.isNumber)
                return .none
            case let .portProtoChanged(id, proto):
                state.portsEdited = true
                state.ports[id: id]?.proto = proto
                return .none
            case let .removePortTapped(id):
                state.portsEdited = true
                state.ports.remove(id: id)
                return .none

            case .addVariableTapped:
                state.env.append(EnvRow(id: uuid()))
                return .none
            case let .envKeyChanged(id, text):
                // A paste of several KEY=value lines fills one row per line.
                if let pairs = NewContainerText.envLines(text), let index = state.env.index(id: id) {
                    let rows = pairs.map { EnvRow(id: uuid(), key: $0.key, value: $0.value) }
                    state.env.remove(at: index)
                    for (offset, row) in rows.enumerated() { state.env.insert(row, at: index + offset) }
                    return .none
                }
                state.env[id: id]?.key = text
                return .none
            case let .envValueChanged(id, text):
                state.env[id: id]?.value = text
                return .none
            case let .removeVariableTapped(id):
                state.env.remove(id: id)
                return .none

            case .addVolumeTapped:
                state.volumes.append(VolumeRow(id: uuid()))
                return .none
            case let .volumeSourceChanged(id, text):
                state.volumes[id: id]?.source = text
                return .none
            case let .volumeTargetChanged(id, text):
                state.volumes[id: id]?.target = text
                return .none
            case let .removeVolumeTapped(id):
                state.volumes.remove(id: id)
                return .none

            case let .commandChanged(text):
                state.command = text
                return .none
            case let .entrypointChanged(text):
                state.entrypoint = text
                return .none
            case let .workingDirChanged(text):
                state.workingDir = text
                return .none
            case let .privilegedChanged(on):
                state.privileged = on
                return .none

            case .createTapped:
                return create(&state, start: false)
            case .createAndStartTapped:
                return create(&state, start: true)

            case let .createStep(.pulling(progress)):
                if let layer = progress.layer, let total = progress.totalBytes, total > 0 {
                    state.layers[layer] = State.Progress(current: min(progress.currentBytes ?? 0, total), total: total)
                } else if let layer = progress.layer, progress.status.lowercased().contains("complete"), let known = state.layers[layer] {
                    state.layers[layer] = State.Progress(current: known.total, total: known.total)
                }
                let current = state.layers.values.reduce(0) { $0 + $1.current }
                let total = state.layers.values.reduce(0) { $0 + $1.total }
                state.phase = .pulling(current: current, total: total)
                return .none
            case .createStep(.creating):
                state.phase = .creating
                return .none
            case let .createStep(.created(id)):
                guard state.startsAfterCreate else {
                    state.phase = .editing
                    return .send(.delegate(.finished(containerID: id, started: false)))
                }
                return start(&state, id)

            case let .createFailed(error):
                state.phase = .editing
                state.layers = [:]
                if error.code == .inUse, !state.trimmedName.isEmpty {
                    state.nameTaken = NewContainerText.nameTaken(state.trimmedName, machine: state.machine)
                } else if error.code != .cancelled {
                    state.failure = error
                }
                return .none

            case let .startFinished(id, nil):
                state.phase = .editing
                return .send(.delegate(.finished(containerID: id, started: true)))
            case let .startFinished(id, .some(error)):
                state.phase = .startFailed(containerID: id, message: error.message)
                return .none

            case .tryAgainTapped:
                guard case let .startFailed(id, _) = state.phase else { return .none }
                return start(&state, id)

            case .closeTapped:
                guard case let .startFailed(id, _) = state.phase else { return .run { _ in await dismiss() } }
                state.phase = .editing
                return .send(.delegate(.finished(containerID: id, started: false)))

            case .cancelTapped:
                // While pulling or creating, Cancel stops the run and keeps the sheet; else it closes the sheet.
                if state.phase.isWorking, !isStarting(state.phase) {
                    state.phase = .editing
                    state.layers = [:]
                    return .cancel(id: CancelID.create)
                }
                return .merge(.cancel(id: CancelID.ports), .run { _ in await dismiss() })

            case .delegate:
                return .none
            }
        }
    }

    private func isStarting(_ phase: Phase) -> Bool {
        if case .starting = phase { return true }
        return false
    }

    /// Docker Hub suggestions (300 ms after typing stops) and the image's exposed ports for the Ports rows.
    private func lookUp(_ state: inout State, search: Bool) -> Effect<Action> {
        let term = state.trimmedImage
        let machine = state.machine
        guard !term.isEmpty, state.imageProblem == nil else {
            state.suggestions = []
            return .cancel(id: CancelID.ports)
        }
        // One effect, 300 ms after typing stops: the suggestions first (when searching), then the image's ports.
        return .run { [containersClient, imagesClient, clock] send in
            try await clock.sleep(for: .milliseconds(300))
            if search {
                let repository = NewContainerText.split(term).repository
                let found = (try? await imagesClient.search(repository, 6)) ?? []
                await send(.suggestionsLoaded(term, found))
            }
            let mappings = (try? await containersClient.exposedPorts(machine, term)) ?? []
            await send(.exposedPortsLoaded(term, mappings))
        }
        .cancellable(id: CancelID.ports, cancelInFlight: true)
    }

    private func create(_ state: inout State, start: Bool) -> Effect<Action> {
        guard state.canCreate else { return .none }
        state.startsAfterCreate = start
        state.failure = nil
        state.nameTaken = nil
        state.suggestions = []
        state.layers = [:]
        state.phase = .creating
        let (machine, spec) = (state.machine, state.spec)
        return .merge(
            .cancel(id: CancelID.ports),
            .run { [containersClient] send in
                do {
                    for try await step in containersClient.create(machine, spec) { await send(.createStep(step)) }
                } catch is CancellationError {
                } catch {
                    await send(.createFailed(DeskError.wrap(error)))
                }
            }
            .cancellable(id: CancelID.create, cancelInFlight: true)
        )
    }

    private func start(_ state: inout State, _ id: String) -> Effect<Action> {
        state.phase = .starting(containerID: id)
        let machine = state.machine
        return .run { [containersClient] send in
            do {
                try await containersClient.start(machine, id)
                await send(.startFinished(containerID: id, nil))
            } catch {
                await send(.startFinished(containerID: id, DeskError.wrap(error)))
            }
        }
    }
}
