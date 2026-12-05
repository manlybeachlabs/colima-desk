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

        public init(mode: Mode = .create, config: MachineConfig = MachineConfig(name: "")) {
            self.mode = mode
            self.config = config
        }

        public var isNew: Bool { mode == .create }
        /// virtiofs needs the vz VM type; qemu machines offer sshfs and 9p only.
        public var mountTypes: [MountType] { config.vmType == .vz ? MountType.allCases : MountType.allCases.filter { $0 != .virtiofs } }
        /// Edit only: what saving does to the machine, in plain words, shown before the person saves.
        public var startNote: String? {
            guard !isNew else { return nil }
            return machineRunning
                ? "\(config.name) is running. Saving restarts it, because Colima applies changes only by starting the machine."
                : "\(config.name) is stopped. Saving starts it, because Colima applies changes only by starting the machine."
        }
        public var title: String { isNew ? "New Machine" : "Edit Machine" }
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
        case loaded(host: HostResources, names: [String], config: MachineConfig?, running: Bool = false)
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
        case saveTapped
        case saved
        case saveFailed(String)
        case cancelTapped
        case delegate(Delegate)

        @CasePathable
        public enum Delegate: Equatable, Sendable {
            /// The machine was created or changed; the page closes the sheet and reloads.
            case saved(name: String)
            case cancelled
        }
    }

    @Dependency(\.machinesClient) var machines
    @Dependency(\.systemClient) var system

    public init() {}

    public var body: some ReducerOf<Self> {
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
                        await send(.loaded(host: host, names: list.map(\.name), config: config, running: running))
                    } catch {
                        await send(.loadFailed(Self.words(error)))
                    }
                }
            case let .loaded(host, names, config, running):
                state.machineRunning = running
                state.host = host
                state.existingNames = names
                if let config {
                    state.config = config
                    state.original = config
                } else if state.isNew {
                    state.config.cpus = min(max(state.config.cpus, 1), state.cpuRange.upperBound)
                    state.config.memoryGiB = Double(min(Int(state.config.memoryGiB), state.memoryRange.upperBound))
                    state.config.diskGiB = min(max(state.config.diskGiB, state.diskRange.lowerBound), state.diskRange.upperBound)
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
                guard state.isNew else { return .none }
                state.config.vmType = type
                if type == .qemu && state.config.mountType == .virtiofs { state.config.mountType = .sshfs }
                if !state.rosettaAllowed { state.config.vzRosetta = false }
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
            case .saveTapped:
                guard state.canSave else { return .none }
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
            case .saved:
                state.isSaving = false
                return .send(.delegate(.saved(name: state.config.name)))
            case let .saveFailed(words):
                state.isSaving = false
                state.saveError = words
                return .none
            case .cancelTapped:
                // Closing the sheet would cancel the running `colima start` and leave a half-made machine.
                guard !state.isSaving else { return .none }
                return .send(.delegate(.cancelled))
            case .delegate:
                return .none
            }
        }
    }

    static func words(_ error: any Error) -> String {
        if let e = error as? DeskError { return e.recovery.map { "\(e.message). \($0)." } ?? e.message }
        return error.localizedDescription
    }
}
