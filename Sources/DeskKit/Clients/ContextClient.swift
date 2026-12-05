import Dependencies
import DependenciesMacros
import Foundation

/// Docker and Kubernetes contexts: read and switch (without the docker CLI).
/// `liveValue` is set by the app root from DeskBackend (`ContextClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ContextClient: Sendable {
    public var dockerContexts: @Sendable () async throws -> [DeskContext]
    public var useDocker: @Sendable (_ name: String) async throws -> Void
    public var kubeContexts: @Sendable () async throws -> [DeskContext]
    public var useKube: @Sendable (_ name: String) async throws -> Void
}

extension ContextClient: TestDependencyKey {
    public static let testValue = ContextClient()
    public static var previewValue: ContextClient { PreviewWorld.value(ContextClient.self) ?? ContextClient() }
}

extension DependencyValues {
    public var contextClient: ContextClient {
        get { self[ContextClient.self] }
        set { self[ContextClient.self] = newValue }
    }
}
