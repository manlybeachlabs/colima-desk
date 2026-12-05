import Dependencies
import DependenciesMacros
import Foundation

/// Containers of one machine: list, inspect, actions, logs and events.
/// `liveValue` is set by the app root from DeskBackend (`ContainersClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct ContainersClient: Sendable {
    /// Every container of the machine, stopped ones too.
    public var list: @Sendable (_ machine: String) async throws -> [Container]
    public var inspect: @Sendable (_ machine: String, _ id: String) async throws -> ContainerDetails
    public var start: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var stop: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var restart: @Sendable (_ machine: String, _ id: String) async throws -> Void
    public var kill: @Sendable (_ machine: String, _ id: String) async throws -> Void
    /// Removes a container; `force` removes a running one too.
    public var remove: @Sendable (_ machine: String, _ id: String, _ force: Bool) async throws -> Void
    /// Log lines; with `follow` it keeps streaming until cancelled.
    public var logs: @Sendable (_ machine: String, _ id: String, _ options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> = { _, _, _ in .finished() }
    /// The machine's Docker events until cancelled.
    public var events: @Sendable (_ machine: String) -> AsyncThrowingStream<ContainerEvent, any Error> = { _ in .finished() }
}

extension ContainersClient: TestDependencyKey {
    public static let testValue = ContainersClient()
    public static var previewValue: ContainersClient { PreviewWorld.value(ContainersClient.self) ?? ContainersClient() }
}

extension DependencyValues {
    public var containersClient: ContainersClient {
        get { self[ContainersClient.self] }
        set { self[ContainersClient.self] = newValue }
    }
}
