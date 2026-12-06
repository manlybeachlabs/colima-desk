import DeskEngine
import DeskKit
import Foundation

/// The engine capability of this run, read once (two pages asking at the same time share one read) and again on a refresh.
public actor EngineCapabilityCache {
    private let detect: @Sendable () async -> EngineCapability
    private let install: @Sendable (_ brew: String, _ formula: String) async -> AsyncThrowingStream<String, any Error>
    private let detectTools: @Sendable () async -> ToolReport
    private var value: EngineCapability?
    private var reading: Task<EngineCapability, Never>?

    /// `install` runs `brew install <formula>` (one formula); `tools` reads the tools Colima Desk needs (D-040), fresh every call.
    public init(detect: @escaping @Sendable () async -> EngineCapability,
                tools: @escaping @Sendable () async -> ToolReport = { ToolReport.allInstalled },
                install: @escaping @Sendable (_ brew: String, _ formula: String) async -> AsyncThrowingStream<String, any Error>) {
        self.detect = detect
        self.detectTools = tools
        self.install = install
    }

    public func tools() async -> ToolReport { await detectTools() }

    /// `brew install <formula>` for one tool with the brew found now; already installed: nothing runs (never an upgrade); no brew: an error
    /// that names the command.
    public func installTool(_ tool: DeskTool) async -> AsyncThrowingStream<String, any Error> {
        if tool == .krunkit { return await installKrunkit() }
        let report = await detectTools()
        if report.isInstalled(tool) { return AsyncThrowingStream { $0.finish() } }
        guard let brew = report.brewPath else {
            return AsyncThrowingStream { $0.finish(throwing: DeskError(.commandFailed, "Homebrew isn't installed",
                                                                       recovery: "Run \(ToolWords.brewInstallCommand([tool])) in Terminal")) }
        }
        return await install(brew, tool.formula)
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
        return await install(brew, "krunkit")
    }
}

extension EngineClient {
    /// The live EngineClient over the backend's cache; a backend without one (tests on fake ports) answers not checked.
    public static func live(backend: Backend) -> Self {
        guard let engines = backend.engines else { return .constant(.notChecked) }
        return EngineClient(
            capability: { refresh in await engines.capability(refresh: refresh) },
            installKrunkit: { relay { await engines.installKrunkit() } },
            tools: { await engines.tools() },
            installTool: { tool in relay { await engines.installTool(tool) } })
    }

    /// Passes an actor's stream on; ending this one (Cancel) ends the inner one, which terminates its brew.
    static func relay(_ make: @escaping @Sendable () async -> AsyncThrowingStream<String, any Error>) -> AsyncThrowingStream<String, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    for try await line in await make() {
                        try Task.checkCancellation()
                        continuation.yield(line)
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
