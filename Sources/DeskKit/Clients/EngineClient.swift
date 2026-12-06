import Dependencies
import Foundation

/// Which engines this Mac offers new machines, and Install Krunkit (D-039). Not a `@DependencyClient`: a test or preview that does not set it
/// reads `EngineCapability.notChecked` (Apple Virtualization, as before D-039) without failing, so features that only create the default
/// machine need no change.
/// `liveValue` is set by the app root from DeskBackend (`EngineClient.live(backend:)`); the fake world sets its own.
public struct EngineClient: Sendable {
    /// The capability, read once per app run; `refresh` reads it again (Retry, after an install).
    public var capability: @Sendable (_ refresh: Bool) async -> EngineCapability
    /// Runs `brew install krunkit` (only when the person pressed Install Krunkit): its output lines, then the end; throws on a failure.
    public var installKrunkit: @Sendable () -> AsyncThrowingStream<String, any Error>
    /// What this Mac has of the tools Colima Desk needs (D-040), read fresh every call (first run, Check Again, after an install).
    public var tools: @Sendable () async -> ToolReport
    /// Runs `brew install <formula>` for one tool (only when the person pressed Install): its output lines, then the end; throws on a failure.
    /// Ending the stream (Cancel) terminates that brew.
    public var installTool: @Sendable (DeskTool) -> AsyncThrowingStream<String, any Error>

    public init(capability: @escaping @Sendable (_ refresh: Bool) async -> EngineCapability,
                installKrunkit: @escaping @Sendable () -> AsyncThrowingStream<String, any Error>,
                tools: (@Sendable () async -> ToolReport)? = nil,
                installTool: (@Sendable (DeskTool) -> AsyncThrowingStream<String, any Error>)? = nil) {
        self.capability = capability
        self.installKrunkit = installKrunkit
        // Not given: every tool found, Krunkit listed as the capability says (so features that only read the capability need no change).
        self.tools = tools ?? {
            let known = await capability(false)
            var report = ToolReport.allInstalled
            report.krunkitEligible = known.isEligible || known.canInstallKrunkit
            if known.isEligible { report.found[.krunkit] = ToolReport.Found(path: "/opt/homebrew/bin/krunkit", version: known.krunkitVersion) }
            report.brewPath = known.brewPath ?? report.brewPath
            return report
        }
        self.installTool = installTool ?? { tool in tool == .krunkit ? installKrunkit() : AsyncThrowingStream { $0.finish() } }
    }

    /// Always the same capability; Install Krunkit prints nothing and ends.
    public static func constant(_ capability: EngineCapability) -> EngineClient {
        EngineClient(capability: { _ in capability }, installKrunkit: { AsyncThrowingStream { $0.finish() } })
    }
}

extension EngineClient: DependencyKey {
    public static var liveValue: EngineClient { PreviewWorld.value(EngineClient.self) ?? .constant(.notChecked) }
    public static let testValue = EngineClient.constant(.notChecked)
    public static var previewValue: EngineClient { PreviewWorld.value(EngineClient.self) ?? .constant(.notChecked) }
}

extension DependencyValues {
    public var engineClient: EngineClient {
        get { self[EngineClient.self] }
        set { self[EngineClient.self] = newValue }
    }
}
