import Dependencies
import DependenciesMacros
import Foundation

/// Resource samples: per container and per machine.
/// `liveValue` is set by the app root from DeskBackend (`StatsClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct StatsClient: Sendable {
    /// Samples of one container about once a second, until cancelled.
    public var container: @Sendable (_ machine: String, _ id: String) -> AsyncThrowingStream<ContainerStats, any Error> = { _, _ in .finished() }
    /// Samples of every running container of the machine, one array per tick.
    public var all: @Sendable (_ machine: String) -> AsyncThrowingStream<[ContainerStats], any Error> = { _ in .finished() }
    /// The machine's usage every few seconds, until cancelled.
    public var machine: @Sendable (_ name: String) -> AsyncThrowingStream<VMUsage, any Error> = { _ in .finished() }
}

extension StatsClient: TestDependencyKey {
    public static let testValue = StatsClient()
    public static var previewValue: StatsClient { PreviewWorld.value(StatsClient.self) ?? StatsClient() }
}

extension DependencyValues {
    public var statsClient: StatsClient {
        get { self[StatsClient.self] }
        set { self[StatsClient.self] = newValue }
    }
}
