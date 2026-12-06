import DeskKit
import Foundation

/// Reads which of the tools Colima Desk needs are on this Mac (D-040): Colima (the program the app uses, `colima version`), the docker
/// command (`docker --version`), Krunkit (the D-039 capability) and Homebrew's `brew`, by the same PATH rules as the engine capability
/// (a private run with `DESK_TOOLS_DIR` looks only in the fakes' folder). Never throws; reads nothing it does not need; installs nothing.
public struct ToolCheck: Sendable {
    private let probe: EngineCapabilityProbe
    private let runner: any ProcessRunning
    private let colimaExecutable: @Sendable () async -> URL?
    private let colimaVersion: @Sendable () async -> String?

    public init(probe: EngineCapabilityProbe, runner: any ProcessRunning = FoundationProcessRunner(),
                colimaExecutable: @escaping @Sendable () async -> URL?, colimaVersion: @escaping @Sendable () async -> String?) {
        self.probe = probe
        self.runner = runner
        self.colimaExecutable = colimaExecutable
        self.colimaVersion = colimaVersion
    }

    public func detect() async -> ToolReport {
        let locator = await probe.locator()
        var report = ToolReport(brewPath: probe.brewPath(locator))
        let colima = await colimaExecutable().flatMap { FileManager.default.isExecutableFile(atPath: $0.path(percentEncoded: false)) ? $0 : nil }
        if let colima {
            report.found[.colima] = ToolReport.Found(path: colima.path(percentEncoded: false), version: await colimaVersion())
        }
        if let docker = locator.locate("docker", override: nil) {
            let printed = try? await runner.run(executable: docker, arguments: ["--version"], environment: await probe.childEnvironment(),
                                                timeout: .seconds(10), onStderrLine: nil)
            if let printed, printed.exitCode == 0 {
                report.found[.docker] = ToolReport.Found(path: docker.path(percentEncoded: false),
                                                         version: EngineCapabilityProbe.version(in: printed.stdoutText))
            }
        }
        // Krunkit (D-039): without Colima yet, Apple silicon and macOS 14 decide (Homebrew's Colima brings a Lima with the krunkit driver);
        // with Colima, the capability decides (an old Colima or a Lima without the driver: no Krunkit row, the engine line says why).
        if colima == nil {
            let host = probe.currentHost()
            report.krunkitEligible = host.appleSilicon && host.macOSMajor >= EngineCapabilityProbe.minimumMacOS
            if report.krunkitEligible, let krunkit = locator.locate("krunkit", override: nil) {
                let printed = try? await runner.run(executable: krunkit, arguments: ["--version"], environment: await probe.childEnvironment(),
                                                    timeout: .seconds(10), onStderrLine: nil)
                if let printed, printed.exitCode == 0 {
                    report.found[.krunkit] = ToolReport.Found(path: krunkit.path(percentEncoded: false),
                                                              version: EngineCapabilityProbe.version(in: printed.stdoutText + printed.stderrText))
                }
            }
        } else {
            let capability = await probe.detect()
            report.krunkitEligible = capability.isEligible || capability.canInstallKrunkit
            if capability.isEligible, let krunkit = locator.locate("krunkit", override: nil) {
                report.found[.krunkit] = ToolReport.Found(path: krunkit.path(percentEncoded: false), version: capability.krunkitVersion)
            }
        }
        return report
    }
}
