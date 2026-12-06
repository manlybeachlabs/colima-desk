import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The Import Image sheet (parity I1): loads the images of a `docker save` archive into the machine, with the bytes sent so far; then
/// names what Docker loaded, or says in plain words why it could not.
@Reducer
public struct ImportFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Phase: Equatable, Sendable {
            case sending(UploadProgress)
            /// The references Docker loaded.
            case done([String])
            case failed(String)
        }

        public var machine: String
        public var file: URL
        public var phase: Phase

        public init(machine: String, file: URL, phase: Phase = .sending(UploadProgress(sentBytes: 0, totalBytes: 0))) {
            self.machine = machine
            self.file = file
            self.phase = phase
        }

        public var isSending: Bool { if case .sending = phase { true } else { false } }

        /// "Sending redis.tar… 2.1 MB of 4.0 MB"
        public var progressLine: String {
            guard case let .sending(p) = phase else { return "" }
            let name = file.lastPathComponent
            return p.totalBytes > 0 ? "Sending \(name)… \(PlainSize.disk(p.sentBytes)) of \(PlainSize.disk(p.totalBytes))" : "Sending \(name)…"
        }

        /// "Loaded redis:7." / "Loaded redis:7 and nginx:1.27."
        public var doneLine: String {
            guard case let .done(made) = phase else { return "" }
            if made.isEmpty { return "Docker loaded the file." }
            return "Loaded " + ListFormatter.localizedString(byJoining: made) + "."
        }
    }

    public enum Action: Equatable, Sendable {
        case start
        case progressed(UploadProgress)
        case failed(DeskError)
        case cancelTapped
        case closeTapped
        case chooseAnotherTapped
        case delegate(Delegate)

        @CasePathable
        public enum Delegate: Equatable, Sendable {
            /// Docker loaded images: the page reads its list again.
            case loaded([String])
            case close
            case chooseAnother
        }
    }

    enum CancelID { case load }

    @Dependency(\.imagesClient) var images

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .start:
                state.phase = .sending(UploadProgress(sentBytes: 0, totalBytes: 0))
                let (machine, file) = (state.machine, state.file)
                return .run { send in
                    do {
                        for try await progress in images.load(machine, file) { await send(.progressed(progress)) }
                    } catch {
                        await send(.failed(.wrap(error)))
                    }
                }
                .cancellable(id: CancelID.load, cancelInFlight: true)
            case let .progressed(progress):
                if let made = progress.made {
                    state.phase = .done(made)
                    return .send(.delegate(.loaded(made)))
                }
                state.phase = .sending(progress)
                return .none
            case let .failed(error):
                guard error.code != .cancelled else { return .none }
                state.phase = .failed(error.message + (error.recovery.map { ". \($0)." } ?? "."))
                return .none
            case .cancelTapped:
                return .merge(.cancel(id: CancelID.load), .send(.delegate(.close)))
            case .closeTapped:
                return .send(.delegate(.close))
            case .chooseAnotherTapped:
                return .send(.delegate(.chooseAnother))
            case .delegate:
                return .none
            }
        }
    }
}
