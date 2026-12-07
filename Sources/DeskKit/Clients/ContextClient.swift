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
    /// The person's choice for docker commands, a context name (T7: kept across the chosen machine's stops); nil when never chosen.
    /// Every `useDocker` of the live client stores it, so each place that switches docker (toolbar chip, banners, Settings, Machines,
    /// `cdesk context use`) makes the choice.
    public var chosenDocker: @Sendable () async -> String? = { nil }
    /// Stores the choice without switching (a change seen outside the app, a create with "docker commands use it").
    public var rememberDocker: @Sendable (_ name: String?) async -> Void = { _ in }
    /// Writes the machine's Docker context back as Colima writes it and makes it current (T7: the chosen machine is stopped and Colima's
    /// stop removed its context; docker commands then wait for the machine, as with Docker Desktop and OrbStack, instead of going elsewhere).
    public var restoreMachineContext: @Sendable (_ machine: String) async throws -> Void
}

extension ContextClient {
    /// The four context calls alone (callers from before T7): no stored choice, nothing written back.
    public init(dockerContexts: @escaping @Sendable () async throws -> [DeskContext], useDocker: @escaping @Sendable (_ name: String) async throws -> Void,
                kubeContexts: @escaping @Sendable () async throws -> [DeskContext], useKube: @escaping @Sendable (_ name: String) async throws -> Void) {
        self.init(dockerContexts: dockerContexts, useDocker: useDocker, kubeContexts: kubeContexts, useKube: useKube,
                  chosenDocker: { nil }, rememberDocker: { _ in }, restoreMachineContext: { _ in })
    }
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
        if DockerContextNaming.machine(of: docker) == nil { return "docker commands don't use Colima now." }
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
