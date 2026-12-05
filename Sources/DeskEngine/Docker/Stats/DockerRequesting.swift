import DeskKit
import Foundation

/// What the stats and archive adapters need from the transport: a GET whose successful body is streamed.
/// An error status is thrown as a DeskError. Cancelling the stream closes the connection.
public protocol DockerRequesting: Sendable {
    func get(_ suffix: String, query: [String: String]) async throws -> AsyncThrowingStream<Data, any Error>
}

/// `DockerRequesting` on the engine transport.
public struct EngineRequester: DockerRequesting {
    public let engine: DockerEngine

    public init(engine: DockerEngine) { self.engine = engine }

    public func get(_ suffix: String, query: [String: String]) async throws -> AsyncThrowingStream<Data, any Error> {
        var target = suffix
        if !query.isEmpty {
            var allowed = CharacterSet.urlQueryAllowed
            allowed.remove(charactersIn: "&+=#?")
            target += "?" + query.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value.addingPercentEncoding(withAllowedCharacters: allowed) ?? $0.value)" }.joined(separator: "&")
        }
        let response = try await engine.stream("GET", target)
        let source = response.body
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    for try await bytes in source { continuation.yield(Data(bytes)) }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
