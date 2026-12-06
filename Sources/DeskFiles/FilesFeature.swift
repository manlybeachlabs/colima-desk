import ComposableArchitecture
import DeskKit
import Foundation

/// The Files tab of a container: browse the filesystem, preview small text files, download to Downloads, copy a path.
@Reducer
public struct FilesFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Listing: Equatable, Sendable {
            case idle
            case loading
            case loaded([FileEntry])
            case failed(message: String, recovery: String?)
        }

        public enum Preview: Equatable, Sendable {
            case none
            case loading
            case text(String, truncated: Bool)
            case unavailable(String)
        }

        public var machine: String
        public var containerID: String
        public var containerName: String
        public var path: String
        /// The top the browser can reach: "/" for a container (and an image), "/volume" for a volume's helper. Up and the path bar stop here.
        public var root: String
        public var listing: Listing = .idle
        /// The backend stopped the scan early (`FileListing.truncated`): the list may miss entries, the page says so.
        public var listingTruncated = false
        public var sortColumn: FilesMath.Column = .name
        public var sortAscending = true
        public var selection: String?
        public var preview: Preview = .none
        public var toast: String?

        public init(machine: String, containerID: String, name: String? = nil, path: String = "/", root: String = "/") {
            self.machine = machine
            self.containerID = containerID
            self.containerName = name ?? String(containerID.prefix(12))
            self.root = root
            self.path = FilesMath.isInside(path, root: root) ? path : root
        }

        public var entries: [FileEntry] {
            if case .loaded(let entries) = listing { return FilesMath.sorted(entries, by: sortColumn, ascending: sortAscending) }
            return []
        }
        public var selectedEntry: FileEntry? { selection.flatMap { path in entries.first { $0.path == path } } }
        public var crumbs: [FilesMath.Crumb] { FilesMath.crumbs(path, root: root) }
        public var canGoUp: Bool { path != "/" && path != root }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case navigate(String)
        case up
        case refresh
        case listed(path: String, [FileEntry], truncated: Bool = false)
        case listFailed(path: String, DeskError)
        case select(String?)
        case open(String)
        case previewLoaded(path: String, Data)
        case previewFailed(path: String, DeskError)
        case sort(FilesMath.Column)
        case download
        case downloaded(String)
        case downloadFailed(String)
        case copyPath
        case dismissToast
    }

    enum CancelID { case list, preview, toast }

    @Dependency(\.archiveClient) var archiveClient
    @Dependency(\.hostClient) var hostClient
    @Dependency(\.filesSaveClient) var saveClient
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.listing == .idle else { return .none }
                return load(&state)

            case .onDisappear:
                if state.listing == .loading { state.listing = .idle }
                return .merge(.cancel(id: CancelID.list), .cancel(id: CancelID.preview), .cancel(id: CancelID.toast))

            case .navigate(let path):
                // Never above the root (a volume's files are under /volume; the helper's own system is not the volume).
                let wanted = path.isEmpty ? "/" : path
                state.path = FilesMath.isInside(wanted, root: state.root) ? wanted : state.root
                state.selection = nil
                state.preview = .none
                return load(&state)

            case .up:
                guard state.canGoUp else { return .none }
                return .send(.navigate(FilesMath.parent(of: state.path)))

            case .refresh:
                return load(&state)

            case .listed(let path, let entries, let truncated):
                guard path == state.path else { return .none }
                state.listing = .loaded(entries)
                state.listingTruncated = truncated
                if let selection = state.selection, !entries.contains(where: { $0.path == selection }) {
                    state.selection = nil
                    state.preview = .none
                }
                return .none

            case .listFailed(let path, let error):
                guard path == state.path else { return .none }
                state.listing = .failed(message: error.message, recovery: error.recovery)
                return .none

            case .select(let path):
                state.selection = path
                guard let entry = state.selectedEntry else {
                    state.preview = .none
                    return .cancel(id: CancelID.preview)
                }
                switch FilesMath.previewDecision(for: entry) {
                case .noPreview(let why):
                    state.preview = .unavailable(why)
                    return .cancel(id: CancelID.preview)
                case .read:
                    state.preview = .loading
                    let (machine, id, file) = (state.machine, state.containerID, entry.path)
                    return .run { send in
                        do { await send(.previewLoaded(path: file, try await archiveClient.read(machine, id, file, FilesMath.previewLimit))) }
                        catch is CancellationError {}
                        catch { await send(.previewFailed(path: file, DeskError.wrap(error))) }
                    }
                    .cancellable(id: CancelID.preview, cancelInFlight: true)
                }

            case .open(let path):
                guard let entry = state.entries.first(where: { $0.path == path }) else { return .none }
                switch entry.kind {
                case .directory: return .send(.navigate(entry.path))
                case .symlink:
                    if let target = FilesMath.resolve(link: entry) { return .send(.navigate(target)) }
                    return .send(.select(path))
                default: return .send(.select(path))
                }

            case .previewLoaded(let path, let data):
                guard path == state.selection else { return .none }
                if let text = FilesMath.text(of: data) {
                    let size = state.selectedEntry?.size ?? Int64(data.count)
                    state.preview = .text(text, truncated: size > Int64(data.count))
                } else {
                    state.preview = .unavailable(FilesText.noPreviewBinary)
                }
                return .none

            case .previewFailed(let path, let error):
                guard path == state.selection else { return .none }
                state.preview = .unavailable(error.message)
                return .none

            case .sort(let column):
                if state.sortColumn == column { state.sortAscending.toggle() } else { state.sortColumn = column; state.sortAscending = true }
                return .none

            case .download:
                guard let entry = state.selectedEntry, entry.kind == .file else { return .none }
                guard entry.size <= Int64(FilesMath.downloadLimit) else {
                    return toast(&state, "\(entry.name) is too big to download here (\(FilesText.size(entry.size)))")
                }
                let (machine, id) = (state.machine, state.containerID)
                return .run { send in
                    do {
                        let data = try await archiveClient.read(machine, id, entry.path, FilesMath.downloadLimit)
                        _ = try await saveClient.saveToDownloads(entry.name, data)
                        await send(.downloaded(entry.name))
                    } catch is CancellationError {
                    } catch {
                        await send(.downloadFailed("Could not save \(entry.name): \(DeskError.wrap(error).message)"))
                    }
                }

            case .downloaded(let name):
                return toast(&state, FilesText.saved(name))

            case .downloadFailed(let message):
                return toast(&state, message)

            case .copyPath:
                let text = state.selection ?? state.path
                return .merge(.run { _ in await hostClient.copy(text) }, toast(&state, FilesText.copied))

            case .dismissToast:
                state.toast = nil
                return .none
            }
        }
    }

    private func load(_ state: inout State) -> Effect<Action> {
        state.listing = .loading
        let (machine, id, path) = (state.machine, state.containerID, state.path)
        return .run { send in
            do {
                let result = try await archiveClient.listing(machine, id, path)
                await send(.listed(path: path, result.entries, truncated: result.truncated))
            }
            catch is CancellationError {}
            catch { await send(.listFailed(path: path, DeskError.wrap(error))) }
        }
        .cancellable(id: CancelID.list, cancelInFlight: true)
    }

    private func toast(_ state: inout State, _ text: String) -> Effect<Action> {
        state.toast = text
        return .run { send in
            try await clock.sleep(for: .seconds(3))
            await send(.dismissToast)
        }
        .cancellable(id: CancelID.toast, cancelInFlight: true)
    }
}
