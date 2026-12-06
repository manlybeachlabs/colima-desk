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

/// "Use this machine", one way for the app and `cdesk` (m3-rev-4-08): Docker, then Kubernetes when the machine has a context there,
/// and one sentence for the result.
public struct ContextSwitch: Equatable, Sendable {
    public var docker: String
    public var kube: String?

    /// "docker commands now go to work." (never a raw context name, M23); with Kubernetes "docker and kubectl commands now go to work."
    public var sentence: String {
        let words = DockerTargetWords.words(context: docker)
        return kube == nil ? "docker commands now go to \(words)." : "docker and kubectl commands now go to \(words)."
    }
}

extension ContextClient {
    /// Switches Docker to `name`; when a Kubernetes context of that name exists, switches it too. When the Kubernetes switch fails
    /// Docker goes back where it was read before the switch, and the error is thrown.
    public func useMachineContext(_ name: String) async throws -> ContextSwitch {
        let previous = try? await dockerContexts().first(where: \.isCurrent)?.name
        try await useDocker(name)
        guard (try? await kubeContexts().contains(where: { $0.name == name })) == true else { return ContextSwitch(docker: name, kube: nil) }
        do { try await useKube(name) } catch {
            if let previous { try? await useDocker(previous) }
            throw error
        }
        return ContextSwitch(docker: name, kube: name)
    }
}
