import ComposableArchitecture
import DeskKit
import Foundation

/// The Pull Image sheet: search or type a reference, pick a tag, watch the layers.
@Reducer
public struct PullFeature: Sendable {
    public struct Layer: Identifiable, Equatable, Sendable {
        public var id: String
        public var status: String
        public var current: Int64?
        public var total: Int64?

        public var isDone: Bool { status == "Pull complete" || status == "Already exists" }
        public var fraction: Double? {
            if isDone { return 1 }
            guard let current, let total, total > 0 else { return status.hasPrefix("Pulling fs") || status == "Waiting" ? 0 : nil }
            return min(1, Double(current) / Double(total))
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case form
            case pulling
            case done(String)
            case failed(String)
        }

        public var machine: String
        public var reference = ""
        public var results: [CatalogImage] = []
        public var isSearching = false
        /// The line shown when Docker Hub's search failed (offline, rate limited); nil while it answers. Typing a full name still works.
        public var hubNotice: String?
        public var tags: [String] = []
        public var phase: Phase = .form
        public var layers: [Layer] = []
        public var overall = ""
        public var pulled: String?

        public init(machine: String, reference: String = "") {
            self.machine = machine
            self.reference = reference
        }

        public var check: ImageReferenceText.Check { ImageReferenceText.check(reference) }
        public var canPull: Bool { check == .ok && phase == .form }
        public var selectedTag: String? { ImageReferenceText.split(reference.trimmingCharacters(in: .whitespaces)).tag }
        public var repository: String { ImageReferenceText.split(reference.trimmingCharacters(in: .whitespaces)).repository }
        public var isPulling: Bool { phase == .pulling }

        /// Layers done out of layers seen, for the overall bar.
        public var overallFraction: Double? {
            guard !layers.isEmpty else { return nil }
            return layers.reduce(0.0) { $0 + ($1.fraction ?? 0) } / Double(layers.count)
        }
    }

    public enum Action: Equatable, Sendable {
        case referenceChanged(String)
        case searchResponse(String, [CatalogImage])
        case searchFailed(String, DeskError)
        case tagsResponse(String, [String])
        case resultTapped(CatalogImage)
        case tagPicked(String)
        case pullTapped
        case progress(PullProgress)
        case finished(DeskError?)
        case cancelTapped
        case retryTapped
        case closeTapped
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            /// The image arrived: the page reloads its list.
            case pulled(String)
            case close
        }
    }

    enum CancelID { case lookup, pull }

    /// How many Docker Hub results the sheet lists.
    public static let searchLimit = 8

    @Dependency(\.imagesClient) var images
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .referenceChanged(text):
                state.reference = text
                let repository = state.repository
                guard state.check != .empty, repository.count >= 2, !text.contains(" ") else {
                    state.results = []; state.tags = []; state.isSearching = false; state.hubNotice = nil
                    return .cancel(id: CancelID.lookup)
                }
                state.isSearching = true
                return .run { send in
                    try await clock.sleep(for: .milliseconds(300))
                    let found: [CatalogImage]
                    do {
                        found = try await images.search(repository, PullFeature.searchLimit).map(CatalogImage.init)
                    } catch is CancellationError {
                        return
                    } catch {
                        // Not swallowed: the sheet says Docker Hub cannot be reached (m3-rev-3-02); the tags would fail the same way.
                        await send(.searchFailed(repository, DeskError.wrap(error)))
                        return
                    }
                    await send(.searchResponse(repository, found))
                    let tags = ((try? await images.tags(repository)) ?? []).map(\.name)
                    await send(.tagsResponse(repository, tags))
                }
                .cancellable(id: CancelID.lookup, cancelInFlight: true)

            case let .searchResponse(query, found):
                guard query == state.repository else { return .none }
                state.results = found
                state.isSearching = false
                state.hubNotice = nil
                return .none

            case let .searchFailed(query, error):
                guard query == state.repository else { return .none }
                state.results = []
                state.tags = []
                state.isSearching = false
                state.hubNotice = error.message.contains("limiting")
                    ? "Docker Hub is limiting requests. Type a full image name to pull."
                    : "Offline: Docker Hub cannot be reached. Type a full image name to pull."
                return .none

            case let .tagsResponse(repository, tags):
                guard repository == state.repository else { return .none }
                state.tags = tags
                return .none

            case let .resultTapped(result):
                state.reference = result.name
                state.results = []
                state.isSearching = false
                return .run { send in
                    let tags = ((try? await images.tags(result.name)) ?? []).map(\.name)
                    await send(.tagsResponse(result.name, tags))
                }
                .cancellable(id: CancelID.lookup, cancelInFlight: true)

            case let .tagPicked(tag):
                state.reference = state.repository + ":" + tag
                return .none

            case .pullTapped, .retryTapped:
                guard state.check == .ok else { return .none }
                if case .failed = state.phase {} else if state.phase != .form { return .none }
                let reference = state.reference.trimmingCharacters(in: .whitespaces)
                state.phase = .pulling
                state.layers = []
                state.overall = "Contacting the registry"
                state.results = []
                let machine = state.machine
                return .run { send in
                    do {
                        for try await progress in images.pull(machine, reference) { await send(.progress(progress)) }
                        await send(.finished(nil))
                    } catch is CancellationError {
                        return
                    } catch {
                        await send(.finished(DeskError.wrap(error)))
                    }
                }
                .cancellable(id: CancelID.pull, cancelInFlight: true)

            case let .progress(p):
                guard state.phase == .pulling else { return .none }
                if let layer = p.layer {
                    if let i = state.layers.firstIndex(where: { $0.id == layer }) {
                        state.layers[i].status = p.status
                        if p.currentBytes != nil { state.layers[i].current = p.currentBytes }
                        if p.totalBytes != nil { state.layers[i].total = p.totalBytes }
                    } else {
                        state.layers.append(Layer(id: layer, status: p.status, current: p.currentBytes, total: p.totalBytes))
                    }
                } else {
                    state.overall = p.status
                }
                return .none

            case let .finished(error):
                guard state.phase == .pulling else { return .none }
                if let error {
                    state.phase = .failed(error.message)
                    return .none
                }
                let reference = state.reference.trimmingCharacters(in: .whitespaces)
                let tagged = ImageReferenceText.split(reference).tag == nil ? reference + ":latest" : reference
                state.phase = .done(tagged)
                state.pulled = tagged
                return .send(.delegate(.pulled(tagged)))

            case .cancelTapped:
                guard state.phase == .pulling else { return .none }
                state.phase = .form
                state.layers = []
                state.overall = ""
                return .cancel(id: CancelID.pull)

            case .closeTapped:
                // A running pull is not closed by mistake: Cancel stops it first.
                guard state.phase != .pulling else { return .none }
                return .merge(.cancel(id: CancelID.lookup), .send(.delegate(.close)))

            case .delegate:
                return .none
            }
        }
    }
}
