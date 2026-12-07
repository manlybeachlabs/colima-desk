import ComposableArchitecture
import DeskKit
import Foundation

/// The New Machine and Edit Machine sheet (MCH-004, MCH-005). Pure reducer: the host's limits come from `SystemClient`, the machine list and
/// the saved machine go through `MachinesClient`.
@Reducer
public struct MachineSheetFeature: Sendable {
    public enum Mode: Equatable, Sendable {
        case create
        case edit(String)
    }

    public enum Load: Equatable, Sendable {
        case loading
        case ready
        case failed(String)
    }

    /// A create, once Create is pressed: the form becomes the progress of the create (the page runs it, so Hide never stops it).
    public enum Phase: Equatable, Sendable {
        case form
        case creating
        /// The create failed: Colima's message in plain words.
        case failed(DeskError)
    }

    /// A question asked over the progress.
    public enum Confirm: Equatable, Sendable {
        /// "Stop creating work?" [Keep Creating] [Stop and Delete]
        case stopCreating
        /// "Delete the partly made work and try again?" [Delete and Try Again]
        case deleteAndTryAgain
        /// The one notice before Kubernetes turns on or off for a running machine (T2, T4).
        case kubernetes(KubernetesNotice)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var mode: Mode
        public var config: MachineConfig
        /// The configuration as it was when the sheet opened (edit only).
        public var original: MachineConfig?
        public var host: HostResources?
        public var existingNames: [String] = []
        public var load: Load = .loading
        public var isSaving = false
        public var saveError: String?
        /// Edit only: whether the machine runs now. Colima applies a change only by starting the machine, so a save of a running machine
        /// restarts it and a save of a stopped machine starts it (Colima 0.10.3 has no way to save the settings without starting).
        public var machineRunning = false
        public var newMountPath = ""
        /// Create only: the form, the progress of the create, or its failure.
        public var phase: Phase = .form
        /// The create's operation, as the queue reports it (steps, lines, fraction).
        public var operation: DeskOperation?
        /// When Create was pressed, and the time now (ticks each second while creating), for "0:50".
        public var createStarted: Date?
        public var now: Date?
        public var confirm: Confirm?
        /// Where docker commands go now, in words ("default"), for the toggle's help; nil when unknown.
        public var dockerTarget: String?
        /// After a failed create: Colima left a partly made machine of this name (a retry must delete it first).
        public var leftover = false
        /// The engines this Mac offers a new machine, and Install Krunkit (D-039). An edit shows the machine's engine read-only.
        public var engine = DefaultEngineFeature.State()

        public init(mode: Mode = .create, config: MachineConfig = MachineConfig(name: "")) {
            self.mode = mode
            self.config = config
        }

        public var isNew: Bool { mode == .create }
        /// virtiofs needs vz; krunkit starts only with sshfs (Colima 0.10.3 with Lima's krunkit driver); qemu offers sshfs and 9p.
        public var mountTypes: [MountType] {
            switch config.vmType {
            case .vz: MountType.allCases
            case .krunkit: [.sshfs]
            case .qemu: MountType.allCases.filter { $0 != .virtiofs }
            }
        }
        /// Why an engine cannot be chosen for this new machine; nil when it can.
        public func engineUnavailable(_ type: VMType) -> String? { engine.capability.flatMap { $0.unavailableReason(type) } }
        /// Edit only: what saving does to the machine, in plain words, shown before the person saves.
        public var startNote: String? {
            guard !isNew else { return nil }
            return machineRunning
                ? "\(config.name) is running. Saving restarts it, because Colima applies changes only by starting the machine."
                : "\(config.name) is stopped. Saving starts it, because Colima applies changes only by starting the machine."
        }
        public var title: String {
            switch phase {
            case .form: isNew ? "New Machine" : "Edit Machine"
            case .creating: "Creating \(config.name)"
            case .failed: "Couldn't create \(config.name)"
            }
        }
        /// The first machine of this Mac: it downloads the Linux image and becomes the target of docker commands (D-037).
        public var isFirstMachine: Bool { isNew && existingNames.isEmpty }
        /// Said before Create (T10): how long it takes.
        public var estimate: String? {
            guard isNew else { return nil }
            return isFirstMachine ? "The first machine downloads about 300 MB and takes 1 to 5 minutes." : "Usually takes under a minute."
        }
        /// Seconds since Create was pressed.
        public var elapsed: TimeInterval {
            guard let createStarted, let now else { return 0 }
            return max(0, now.timeIntervalSince(createStarted))
        }
        public var saveTitle: String { isNew ? "Create" : (machineRunning ? "Save and Restart" : "Save and Start") }
        public var nameProblem: String? { MachineFlags.nameProblem(config.name, existing: existingNames, isNew: isNew) }
        public var cpuRange: ClosedRange<Int> { MachineFlags.cpuRange(host ?? HostResources(cpuCount: 1, memoryBytes: 1 << 30, diskFreeBytes: 0)) }
        public var memoryRange: ClosedRange<Int> { MachineFlags.memoryRange(host ?? HostResources(cpuCount: 1, memoryBytes: 1 << 30, diskFreeBytes: 0)) }
        public var diskRange: ClosedRange<Int> { MachineFlags.diskRange(host ?? HostResources(cpuCount: 1, memoryBytes: 1 << 30, diskFreeBytes: 0), current: original?.diskGiB) }
        /// A warning (not a limit) when the disk is larger than the free space of this Mac: Colima disks are sparse (m3-rev-1-04).
        public var diskWarning: String? {
            guard let host else { return nil }
            return MachineFlags.diskWarning(host, size: config.diskGiB, current: original?.diskGiB)
        }
        public var rosettaAllowed: Bool { MachineFlags.rosettaAllowed(vmType: config.vmType, arch: config.arch) }
        public var summary: String { MachineFlags.summary(config, original: original) }
        public var hasChanges: Bool { original.map { MachineFlags.summary(config, original: $0) != "colima start --profile \($0.name)" } ?? true }
        public var canSave: Bool {
            load == .ready && !isSaving && !config.name.isEmpty && nameProblem == nil && hasChanges
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case loaded(host: HostResources, names: [String], config: MachineConfig?, running: Bool = false, engine: EngineCapability = .notChecked)
        case loadFailed(String)
        case retryTapped
        case nameChanged(String)
        case runtimeChanged(ContainerRuntime)
        case vmTypeChanged(VMType)
        case archChanged(MachineArch)
        case cpusChanged(Int)
        case memoryChanged(Int)
        case diskChanged(Int)
        case kubernetesToggled(Bool)
        case kubernetesVersionChanged(String)
        case rosettaToggled(Bool)
        case newMountPathChanged(String)
        case addMountTapped
        case mountWritableToggled(Int)
        case removeMountTapped(Int)
        case mountTypeChanged(MountType)
        case activateToggled(Bool)
        /// The page reports the create's operation and its end.
        case operationUpdated(DeskOperation)
        /// `leftover`: the failed create left a partly made machine (it is listed).
        case createFinished(DeskError?, leftover: Bool = false)
        case tick(Date)
        case hideTapped
        case stopCreatingTapped
        case keepCreatingTapped
        case stopCreatingConfirmed
        case tryAgainTapped
        case deleteAndTryAgainConfirmed
        case closeTapped
        case saveTapped
        /// The Kubernetes notice's Turn On / Turn Off; its Cancel is `keepCreatingTapped` (the dialog goes, nothing changes).
        case kubernetesConfirmed
        case saved
        case saveFailed(String)
        case cancelTapped
        case delegate(Delegate)
        /// The Engine row's Install Krunkit, its output, the (i) (D-039).
        case engine(DefaultEngineFeature.Action)

        @CasePathable
        public enum Delegate: Equatable, Sendable {
            /// The machine was created or changed; the page closes the sheet and reloads.
            case saved(name: String)
            case cancelled
            /// Create pressed: the page runs the create (it outlives the sheet).
            case create(MachineConfig)
            /// Hide: the sheet closes, the create goes on in the Machines row.
            case hide(name: String)
            /// Stop and Delete: the page cancels the create and deletes the partly made machine.
            case stopCreating(name: String)
            /// Try Again; `deleteFirst` when Colima left a partly made machine.
            case tryAgain(MachineConfig, deleteFirst: Bool)
            /// A running machine's Kubernetes changed and the notice was confirmed: the page runs the edit, its steps in the detail (T2, T3).
            case applyEdit(MachineConfig)
        }
    }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.systemClient) var system
    @Dependency(\.engineClient) var engines
    @Dependency(\.continuousClock) var clock
    @Dependency(\.date) var date

    enum CancelID { case tick }

    public init() {}

    public var body: some ReducerOf<Self> {
        Scope(state: \.engine, action: \.engine) { DefaultEngineFeature() }
        Reduce { state, action in
            switch action {
            case .onAppear, .retryTapped:
                state.load = .loading
                let mode = state.mode
                return .run { send in
                    do {
                        let host = try await system.hostResources()
                        let list = (try? await machines.list()) ?? []
                        var config: MachineConfig?
                        var running = false
                        if case .edit(let name) = mode {
                            config = try await machines.config(name)
                            running = list.first { $0.name == name }?.status == .running
                        }
                        let engine = mode == .create ? await engines.capability(false) : .notChecked
                        await send(.loaded(host: host, names: list.map(\.name), config: config, running: running, engine: engine))
                    } catch {
                        await send(.loadFailed(Self.words(error)))
                    }
                }
            case let .loaded(host, names, config, running, engine):
                state.machineRunning = running
                if state.isNew, engine.missing != .notChecked {
                    let first = state.engine.capability == nil
                    state.engine.capability = engine
                    // A new machine starts on the engine the Mac offers; a Krunkit it cannot run yet waits behind Install Krunkit (D-039).
                    if first, config == nil, state.engine.chosen == nil { state.config.setEngine(engine.defaultVMType, rosetta: engine.rosetta) }
                    if state.config.vmType == .krunkit, !engine.isEligible { state.config.setEngine(.vz, rosetta: engine.rosetta) }
                }
                state.host = host
                state.existingNames = names
                if let config {
                    state.config = config
                    state.original = config
                } else if state.isNew {
                    state.config.cpus = min(max(state.config.cpus, 1), state.cpuRange.upperBound)
                    state.config.memoryGiB = Double(min(Int(state.config.memoryGiB), state.memoryRange.upperBound))
                    state.config.diskGiB = min(max(state.config.diskGiB, state.diskRange.lowerBound), state.diskRange.upperBound)
                    // The first machine becomes the target of docker commands by itself; a later one never switches silently (D-037).
                    if names.isEmpty { state.config.activate = true }
                }
                state.load = .ready
                return .none
            case let .loadFailed(words):
                state.load = .failed(words)
                return .none
            case let .nameChanged(name):
                guard state.isNew else { return .none }
                state.config.name = name
                state.saveError = nil
                return .none
            case let .runtimeChanged(runtime):
                guard state.isNew else { return .none }
                state.config.runtime = runtime
                return .none
            case let .vmTypeChanged(type):
                // The engine is fixed once a machine exists; an engine the Mac cannot give is not chosen (D-039).
                guard state.isNew, state.engineUnavailable(type) == nil else { return .none }
                let rosetta = state.engine.capability?.rosetta ?? false
                state.config.setEngine(type, rosetta: type == .vz && (rosetta || state.config.vzRosetta))
                if !state.rosettaAllowed { state.config.vzRosetta = false }
                return .none
            case .engine(.useVZTapped):
                return .send(.vmTypeChanged(.vz))
            case .engine(.useKrunkitTapped):
                return .send(.vmTypeChanged(.krunkit))
            case let .engine(.loaded(capability)):
                // After Install Krunkit: the new machine moves to Krunkit once the Mac can run it.
                if state.isNew, capability.isEligible, state.engine.install != nil, state.config.vmType != .krunkit {
                    return .send(.vmTypeChanged(.krunkit))
                }
                return .none
            case .engine:
                return .none
            case let .archChanged(arch):
                guard state.isNew else { return .none }
                state.config.arch = arch
                if !state.rosettaAllowed { state.config.vzRosetta = false }
                return .none
            case let .cpusChanged(value):
                state.config.cpus = min(max(value, state.cpuRange.lowerBound), state.cpuRange.upperBound)
                return .none
            case let .memoryChanged(value):
                state.config.memoryGiB = Double(min(max(value, state.memoryRange.lowerBound), state.memoryRange.upperBound))
                return .none
            case let .diskChanged(value):
                state.config.diskGiB = min(max(value, state.diskRange.lowerBound), state.diskRange.upperBound)
                return .none
            case let .kubernetesToggled(on):
                state.config.kubernetes = on
                if !on { state.config.kubernetesVersion = nil }
                return .none
            case let .kubernetesVersionChanged(text):
                let trimmed = text.trimmingCharacters(in: .whitespaces)
                state.config.kubernetesVersion = trimmed.isEmpty ? nil : trimmed
                return .none
            case let .rosettaToggled(on):
                state.config.vzRosetta = on && state.rosettaAllowed
                return .none
            case let .newMountPathChanged(text):
                state.newMountPath = text
                return .none
            case .addMountTapped:
                let path = state.newMountPath.trimmingCharacters(in: .whitespaces)
                guard !path.isEmpty, !state.config.mounts.contains(where: { $0.location == path }) else { return .none }
                state.config.mounts.append(MachineMount(location: path))
                state.newMountPath = ""
                return .none
            case let .mountWritableToggled(index):
                guard state.config.mounts.indices.contains(index) else { return .none }
                state.config.mounts[index].writable.toggle()
                return .none
            case let .removeMountTapped(index):
                guard state.config.mounts.indices.contains(index) else { return .none }
                state.config.mounts.remove(at: index)
                return .none
            case let .mountTypeChanged(type):
                // Colima does not change the mount type after creation, and virtiofs needs vz.
                guard state.isNew, state.mountTypes.contains(type) else { return .none }
                state.config.mountType = type
                return .none
            case let .activateToggled(on):
                state.config.activate = on
                return .none
            case .saveTapped where state.isNew:
                guard state.canSave else { return .none }
                return beginCreate(&state, deleteFirst: nil)
            case let .operationUpdated(operation):
                guard operation.machine == state.config.name, state.phase != .form else { return .none }
                state.operation = operation
                return .none
            case let .createFinished(error, leftover):
                state.isSaving = false
                state.confirm = nil
                guard let error else {
                    state.phase = .form
                    return .merge(.cancel(id: CancelID.tick), .send(.delegate(.saved(name: state.config.name))))
                }
                if error.code == .cancelled { return .cancel(id: CancelID.tick) }
                state.phase = .failed(error)
                state.leftover = leftover
                return .cancel(id: CancelID.tick)
            case let .tick(date):
                state.now = date
                return .none
            case .hideTapped:
                guard state.phase == .creating else { return .none }
                return .merge(.cancel(id: CancelID.tick), .send(.delegate(.hide(name: state.config.name))))
            case .stopCreatingTapped:
                guard state.phase == .creating else { return .none }
                state.confirm = .stopCreating
                return .none
            case .keepCreatingTapped:
                state.confirm = nil
                return .none
            case .stopCreatingConfirmed:
                guard state.confirm == .stopCreating else { return .none }
                state.confirm = nil
                return .send(.delegate(.stopCreating(name: state.config.name)))
            case .tryAgainTapped:
                guard case .failed = state.phase else { return .none }
                if state.leftover {
                    state.confirm = .deleteAndTryAgain
                    return .none
                }
                return beginCreate(&state, deleteFirst: false)
            case .deleteAndTryAgainConfirmed:
                guard state.confirm == .deleteAndTryAgain else { return .none }
                state.confirm = nil
                return beginCreate(&state, deleteFirst: true)
            case .closeTapped:
                guard case .failed = state.phase else { return .none }
                return .send(.delegate(.cancelled))
            case .saveTapped:
                guard state.canSave else { return .none }
                if !state.isNew, state.machineRunning, let original = state.original, original.kubernetes != state.config.kubernetes {
                    state.confirm = .kubernetes(KubernetesNotice(machine: state.config.name, turningOn: state.config.kubernetes))
                    return .none
                }
                state.isSaving = true
                state.saveError = nil
                let config = state.config
                let isNew = state.isNew
                return .run { send in
                    do {
                        if isNew { try await machines.create(config) } else { try await machines.edit(config) }
                        await send(.saved)
                    } catch {
                        await send(.saveFailed(Self.words(error)))
                    }
                }
            case .kubernetesConfirmed:
                guard case .kubernetes = state.confirm else { return .none }
                state.confirm = nil
                return .send(.delegate(.applyEdit(state.config)))
            case .saved:
                state.isSaving = false
                return .send(.delegate(.saved(name: state.config.name)))
            case let .saveFailed(words):
                state.isSaving = false
                state.saveError = words
                return .none
            case .cancelTapped:
                // Closing the sheet would cancel the running `colima start` and leave a half-made machine: a create offers Stop and Delete.
                if state.phase == .creating { state.confirm = .stopCreating; return .none }
                guard !state.isSaving else { return .none }
                return .send(.delegate(.cancelled))
            case .delegate:
                return .none
            }
        }
    }

    /// Create (or Try Again): the form becomes the progress at once (T9), the page runs the create.
    private func beginCreate(_ state: inout State, deleteFirst: Bool?) -> Effect<Action> {
        state.isSaving = true
        state.saveError = nil
        state.phase = .creating
        state.operation = nil
        state.leftover = false
        let started = date.now
        state.createStarted = started
        state.now = started
        let config = state.config
        let delegate: Action.Delegate = deleteFirst.map { .tryAgain(config, deleteFirst: $0) } ?? .create(config)
        return .merge(
            .send(.delegate(delegate)),
            .run { [clock, date] send in
                for await _ in clock.timer(interval: .seconds(1)) { await send(.tick(date.now)) }
            }.cancellable(id: CancelID.tick, cancelInFlight: true))
    }

    static func words(_ error: any Error) -> String {
        if let e = error as? DeskError { return e.recovery.map { "\(e.message). \($0)." } ?? e.message }
        return error.localizedDescription
    }
}
