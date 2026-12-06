import DeskEngine
import DeskKit
import Foundation

/// The engine capability of this run, read once (two pages asking at the same time share one read) and again on a refresh.
public actor EngineCapabilityCache {
    private let detect: @Sendable () async -> EngineCapability
    private let install: @Sendable (_ brew: String) async -> AsyncThrowingStream<String, any Error>
    private var value: EngineCapability?
    private var reading: Task<EngineCapability, Never>?

    public init(detect: @escaping @Sendable () async -> EngineCapability,
                install: @escaping @Sendable (_ brew: String) async -> AsyncThrowingStream<String, any Error>) {
        self.detect = detect
        self.install = install
    }

    public func capability(refresh: Bool) async -> EngineCapability {
        if !refresh, let value { return value }
        if !refresh, let reading { return await reading.value }
        let task = Task { await detect() }
        reading = task
        let read = await task.value
        value = read
        reading = nil
        return read
    }

    /// `brew install krunkit` with the brew found by the last read; no brew: an error that names the command.
    public func installKrunkit() async -> AsyncThrowingStream<String, any Error> {
        guard let brew = await capability(refresh: false).brewPath else {
            return AsyncThrowingStream { $0.finish(throwing: DeskError(.commandFailed, "Homebrew isn't installed", recovery: "Run \(EngineCapability.installCommand) in a terminal")) }
        }
        return await install(brew)
    }
}

extension EngineClient {
    /// The live EngineClient over the backend's cache; a backend without one (tests on fake ports) answers not checked.
    public static func live(backend: Backend) -> Self {
        guard let engines = backend.engines else { return .constant(.notChecked) }
        return EngineClient(
            capability: { refresh in await engines.capability(refresh: refresh) },
            installKrunkit: {
                AsyncThrowingStream { continuation in
                    let task = Task {
                        do {
                            for try await line in await engines.installKrunkit() { continuation.yield(line) }
                            continuation.finish()
                        } catch {
                            continuation.finish(throwing: error)
                        }
                    }
                    continuation.onTermination = { _ in task.cancel() }
                }
            })
    }
}
