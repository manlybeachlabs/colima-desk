import DeskEngine
import DeskKit
import Foundation

extension Backend {
    /// True for a run that is not the person's real use (settings suite, login item and window restoration stay private).
    public static func isPrivateRun(environment: [String: String] = ProcessInfo.processInfo.environment) -> Bool {
        PrivateRun.isPrivate(environment)
    }

    /// The backend of the app and `cdesk`, on the DeskEngine adapters. The environment chooses the executables and homes (COLIMA_PATH,
    /// COLIMA_HOME, KUBECONFIG), so the same code runs on the fake Colima of the tests. Volumes and networks answer `notBuiltYet` until
    /// their adapter merges (LiveDockerPort).
    public static func live(environment: [String: String] = ProcessInfo.processInfo.environment, policy: PollPolicy = .standard) -> Backend {
        let system = SystemAdapter(environment: HostEnvironment(variables: environment, home: environment["HOME"]))
        // COLIMA_PATH (dev and test runs on the fake Colima) wins over the path chosen in Settings, so a test never reaches the real one.
        let override = environment["COLIMA_PATH"].flatMap { $0.isEmpty ? nil : $0 }
        let colima = ColimaCLI(locate: {
            if let override { return URL(fileURLWithPath: override) }
            return await system.colimaPath().map { URL(fileURLWithPath: $0) }
        }, environment: environment)
        let colimaURL: @Sendable () async -> URL? = {
            if let override { return URL(fileURLWithPath: override) }
            return await system.colimaPath().map { URL(fileURLWithPath: $0) }
        }
        let probe = EngineCapabilityProbe(environment: environment, colimaExecutable: colimaURL,
                                          colimaVersion: { try? await colima.version() })
        let toolCheck = ToolCheck(probe: probe, colimaExecutable: colimaURL, colimaVersion: { try? await colima.version() })
        let engines = EngineCapabilityCache(detect: { await probe.detect() }, tools: { await toolCheck.detect() }, install: { brew, formula in
            HomebrewInstaller.run(brew: URL(fileURLWithPath: brew), formula: formula, environment: await probe.childEnvironment())
        })
        return Backend(colima: colima, docker: Backend.liveDocker,
                       kube: KubectlAdapter.discover(environment: environment, colimaPath: override),
                       system: system, policy: policy, engines: engines)
    }
}
