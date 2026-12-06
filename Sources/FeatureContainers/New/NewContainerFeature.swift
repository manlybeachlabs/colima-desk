import ComposableArchitecture
import DeskKit
import Foundation

/// New Container (T11): the sheet that runs an image on the picked machine. Skeleton: the state, the delegate and Cancel; the form, the
/// client call and the result come with A5 (docs/spec-containers-new.md).
@Reducer
public struct NewContainerFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        /// The machine the container runs on.
        public var machine: String
        /// The image reference, prefilled from an image row's Run… (`new?image=<ref>`); empty when opened from Containers.
        public var image: String

        public init(machine: String, image: String? = nil) {
            self.machine = machine
            self.image = image ?? ""
        }
    }

    public enum Action: Equatable, Sendable {
        case imageChanged(String)
        case cancelTapped
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            /// The container was created (and started when `started`).
            case finished(containerID: String, started: Bool)
        }
    }

    @Dependency(\.dismiss) var dismiss

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .imageChanged(image):
                state.image = image
                return .none
            case .cancelTapped:
                let dismiss = dismiss
                return .run { _ in await dismiss() }
            case .delegate:
                return .none
            }
        }
    }
}
