import Dependencies

/// The main window tells the live backend whether someone can see it (`Backend.beginLive` / `endLive`): it polls fast and follows
/// Docker events only then. The fake backend has nothing to tell (`none`).
struct LiveViewerClient: Sendable {
    var begin: @Sendable () async -> Void
    var end: @Sendable () async -> Void

    static let none = LiveViewerClient(begin: {}, end: {})
}

extension LiveViewerClient: DependencyKey {
    static let liveValue = LiveViewerClient.none
    static let testValue = LiveViewerClient.none
}

extension DependencyValues {
    var liveViewer: LiveViewerClient {
        get { self[LiveViewerClient.self] }
        set { self[LiveViewerClient.self] = newValue }
    }
}
