import DeskKit
import Foundation

// The engine capability of the fake Mac (D-039) and a fake `brew install krunkit` that prints Homebrew-like lines and makes Krunkit appear.

extension World {
    /// Sets what the fake Mac offers: `.eligible`, `.krunkitMissing`, or a missing piece.
    public func setEngineCapability(_ capability: EngineCapability) {
        engineCapability = capability
    }

    /// The lines of the fake `brew install krunkit` (the same shape as Homebrew 4's).
    public static var brewInstallKrunkitLines: [String] { EngineWords.sampleBrewLines }

    func installKrunkit(_ line: @Sendable (String) -> Void) async throws {
        try check()
        guard engineCapability.missing == .krunkit else {
            throw DeskError(.invalidInput, "Krunkit cannot be installed here", recovery: engineCapability.reason)
        }
        guard engineCapability.brewPath != nil else {
            throw DeskError(.commandFailed, "Homebrew isn't installed", recovery: "Run \(EngineCapability.installCommand) in a terminal")
        }
        for text in Self.brewInstallKrunkitLines {
            await pause()
            line(text)
        }
        engineCapability = EngineCapability(missing: nil, krunkitVersion: "1.3.2", rosetta: engineCapability.rosetta, brewPath: engineCapability.brewPath)
    }
}

extension World {
    /// Sets what the fake Mac has of the tools (D-040): Homebrew, and one formula whose install fails.
    public func setTools(docker: Bool? = nil, brew: Bool? = nil, failing: DeskTool? = nil) {
        if let docker { dockerInstalled = docker }
        if let brew { brewInstalled = brew }
        failingInstall = failing
    }

    /// The fake Mac's tools: Colima and docker as installed, Krunkit listed on an Apple silicon fake Mac (eligible, Krunkit missing, or
    /// Colima missing with the capability not read yet).
    func toolReport() -> ToolReport {
        var report = ToolReport(brewPath: brewInstalled ? "/opt/homebrew/bin/brew" : nil)
        if colimaInstalled { report.found[.colima] = ToolReport.Found(path: "/opt/homebrew/bin/colima", version: "0.10.3") }
        if dockerInstalled { report.found[.docker] = ToolReport.Found(path: "/opt/homebrew/bin/docker", version: "28.5.1") }
        report.krunkitEligible = engineCapability.isEligible || engineCapability.canInstallKrunkit
        if engineCapability.isEligible { report.found[.krunkit] = ToolReport.Found(path: "/opt/homebrew/bin/krunkit", version: engineCapability.krunkitVersion) }
        return report
    }

    func installTool(_ tool: DeskTool, _ line: @Sendable (String) -> Void) async throws {
        try check()
        guard brewInstalled else {
            throw DeskError(.commandFailed, "Homebrew isn't installed", recovery: "Run \(ToolWords.brewInstallCommand([tool])) in Terminal")
        }
        if toolReport().isInstalled(tool) { return }
        let lines = ToolWords.sampleBrewLines(tool)
        for (index, text) in lines.enumerated() {
            await pause()
            if failingInstall == tool, index == 2 {
                throw DeskError(.commandFailed, "brew install \(tool.formula) failed (Error: \(tool.formula): Failed to download resource)",
                                recovery: "Run brew install \(tool.formula) in Terminal for the full output")
            }
            line(text)
        }
        switch tool {
        case .colima: colimaInstalled = true
        case .docker: dockerInstalled = true
        case .krunkit:
            engineCapability = EngineCapability(missing: nil, krunkitVersion: "1.3.2", rosetta: engineCapability.rosetta, brewPath: engineCapability.brewPath)
        }
    }
}

extension EngineClient {
    /// The engine client of a fake world.
    public static func fake(_ world: World) -> Self {
        EngineClient(
            capability: { _ in await world.engineCapability },
            installKrunkit: {
                AsyncThrowingStream { continuation in
                    let task = Task {
                        do {
                            try await world.installKrunkit { continuation.yield($0) }
                            continuation.finish()
                        } catch {
                            continuation.finish(throwing: error)
                        }
                    }
                    continuation.onTermination = { _ in task.cancel() }
                }
            },
            tools: { await world.toolReport() },
            installTool: { tool in
                AsyncThrowingStream { continuation in
                    let task = Task {
                        do {
                            try await world.installTool(tool) { continuation.yield($0) }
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
