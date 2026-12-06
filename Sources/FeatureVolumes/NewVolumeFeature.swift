import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The New Volume sheet: one name field (empty: Docker picks a name), checked while typing; Create asks the engine.
@Reducer
public struct NewVolumeFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var name = ""
        /// Names that exist already (a new volume may not reuse one).
        public var existing: Set<String>
        public var isCreating = false
        /// The reason the engine gave when Create failed.
        public var failure: String?
        /// Import from File… (parity V2): the archive being put into the new volume, and the bytes sent so far.
        public var importFile: URL?
        public var importProgress: UploadProgress?

        public init(machine: String, existing: Set<String> = [], name: String = "", failure: String? = nil) {
            self.machine = machine
            self.existing = existing
            self.name = name
            self.failure = failure
        }

        /// One plain sentence when the typed name is not allowed; nil for an empty or allowed name.
        public var problem: String? { failure ?? NewVolumeFeature.problem(for: name, existing: existing) }
        /// An empty name is allowed: Docker picks one (OrbStack's sheet).
        public var canCreate: Bool { (name.isEmpty || NewVolumeFeature.problem(for: name, existing: existing) == nil) && !isCreating }
        public var isImporting: Bool { importFile != nil && failure == nil && isCreating }

        /// "Importing notes.tar… 2.1 MB of 4.0 MB"
        public var importLine: String? {
            guard isImporting, let file = importFile else { return nil }
            let p = importProgress ?? UploadProgress(sentBytes: 0, totalBytes: 0)
            let name = file.lastPathComponent
            return p.totalBytes > 0 ? "Importing \(name)… \(PlainSize.disk(p.sentBytes)) of \(PlainSize.disk(p.totalBytes))" : "Importing \(name)…"
        }
    }

    public enum Action: Equatable, Sendable {
        case nameChanged(String)
        case createTapped
        case cancelTapped
        case created(Volume)
        case createFailed(DeskError)
        /// Import from File…: asks for a .tar archive, then makes the volume with its files.
        case importTapped
        case importFileChosen(URL?)
        case importProgressed(UploadProgress)
        case delegate(Delegate)

        @CasePathable
        public enum Delegate: Equatable, Sendable {
            case created(Volume)
            /// The new volume, and the archive's file name.
            case imported(Volume, file: String)
            case cancelled
        }
    }

    @Dependency(\.volumesClient) var volumes
    @Dependency(\.importFileClient) var importFile
    @Dependency(\.date.now) var now

    enum CancelID { case importing }

    public init() {}

    /// Docker's rule: a letter or digit first, then letters, digits, dot, dash or underscore; at least two characters.
    public static func problem(for name: String, existing: Set<String>) -> String? {
        VolumeName.problem(for: name, existing: existing)
    }

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .nameChanged(name):
                state.name = name
                state.failure = nil
                return .none
            case .createTapped:
                guard state.canCreate else { return .none }
                state.isCreating = true
                state.failure = nil
                let (machine, name) = (state.machine, state.name)
                return .run { send in
                    do { await send(.created(try await volumes.create(machine, name))) }
                    catch { await send(.createFailed(.wrap(error))) }
                }
            case .cancelTapped:
                return .merge(.cancel(id: CancelID.importing), .send(.delegate(.cancelled)))
            case .importTapped:
                guard state.canCreate else { return .none }
                return .run { [importFile] send in await send(.importFileChosen(await importFile.choose("Import from File", ["tar"]))) }
            case let .importFileChosen(file):
                guard let file, state.canCreate else { return .none }
                state.importFile = file
                state.importProgress = nil
                state.isCreating = true
                state.failure = nil
                let (machine, name) = (state.machine, state.name)
                return .run { send in
                    do {
                        for try await progress in volumes.importArchive(machine, name, file) { await send(.importProgressed(progress)) }
                    } catch {
                        await send(.createFailed(.wrap(error)))
                    }
                }
                .cancellable(id: CancelID.importing, cancelInFlight: true)
            case let .importProgressed(progress):
                state.importProgress = progress
                guard let made = progress.made?.first, let file = state.importFile else { return .none }
                state.isCreating = false
                return .send(.delegate(.imported(Volume(name: made, created: now, sizeBytes: progress.totalBytes), file: file.lastPathComponent)))
            case let .created(volume):
                state.isCreating = false
                return .send(.delegate(.created(volume)))
            case let .createFailed(error):
                state.isCreating = false
                guard error.code != .cancelled else { return .none }
                state.failure = error.message + (state.importFile != nil ? (error.recovery.map { ". \($0)." } ?? ".") : "")
                return .none
            case .delegate:
                return .none
            }
        }
    }
}
