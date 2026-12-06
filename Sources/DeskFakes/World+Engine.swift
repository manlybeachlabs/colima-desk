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
            })
    }
}
