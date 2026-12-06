import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// The engine capability of D-039: the pieces in order, the first missing one in plain words, and the start flags of a Krunkit machine.
@Suite struct ColimaEngineCapabilityTests {
    /// A folder of executables named like the tools (scripts), on a PATH of its own.
    struct Tools {
        let dir: String
        init(_ names: [String]) {
            dir = "/tmp/dk-eng-\(UUID().uuidString.prefix(8).lowercased())"
            try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
            for name in names {
                let path = dir + "/" + name
                FileManager.default.createFile(atPath: path, contents: Data("#!/bin/sh\n".utf8))
                chmod(path, 0o755)
            }
        }
        func cleanup() { try? FileManager.default.removeItem(atPath: dir) }
    }

    static func probe(_ tools: Tools, host: EngineCapabilityProbe.Host = .init(appleSilicon: true, macOSMajor: 15), colima: String? = "0.10.3",
                      lima: String = #"{"vmTypes":["krunkit","qemu","vz"]}"#, krunkitCode: Int32 = 0) -> EngineCapabilityProbe {
        let runner = ColimaScriptedRunner { args in
            if args == ["info"] { return (0, lima, "") }
            if args == ["--version"] { return (krunkitCode, krunkitCode == 0 ? "krunkit 1.3.2\n" : "", "") }
            return nil
        }
        return EngineCapabilityProbe(environment: ["PATH": tools.dir, "DESK_NO_DEFAULT_COLIMA": "1"], runner: runner, host: { host },
                                     colimaExecutable: { nil }, colimaVersion: { colima })
    }

    /// Every piece there: eligible, Krunkit's version read, Homebrew found.
    @Test func CASE_ENG_01_eligibleMacReadsKrunkitAndItsVersion() async {
        let tools = Tools(["limactl", "krunkit", "brew"]); defer { tools.cleanup() }
        let capability = await Self.probe(tools).detect()
        #expect(capability.isEligible && capability.defaultVMType == .krunkit)
        #expect(capability.krunkitVersion == "1.3.2" && capability.brewPath == tools.dir + "/brew" && capability.reason == nil)
    }

    /// The first missing piece names the answer, in the order Apple silicon, macOS 14, Colima 0.10, Lima's driver, the krunkit program.
    @Test func CASE_ENG_02_firstMissingPieceInPlainWords() async {
        let tools = Tools(["limactl", "krunkit"]); defer { tools.cleanup() }
        let intel = await Self.probe(tools, host: .init(appleSilicon: false, macOSMajor: 13)).detect()
        #expect(intel.missing == .appleSilicon && intel.reason == "Needs an Apple silicon Mac" && intel.defaultVMType == .vz && !intel.rosetta)
        let old = await Self.probe(tools, host: .init(appleSilicon: true, macOSMajor: 13)).detect()
        #expect(old.missing == .macOS && old.reason == "Needs macOS 14" && old.rosetta)
        let colima = await Self.probe(tools, colima: "0.9.1").detect()
        #expect(colima.missing == .colima && colima.reason == "Needs Colima 0.10 or later")
        let lima = await Self.probe(tools, lima: #"{"vmTypes":["qemu","vz"]}"#).detect()
        #expect(lima.missing == .limaDriver)
        let broken = await Self.probe(tools, krunkitCode: 127).detect()
        #expect(broken.missing == .krunkit && broken.reason == "Krunkit isn't installed" && broken.canInstallKrunkit && broken.brewPath == nil)
        let noProgram = Tools(["limactl", "brew"]); defer { noProgram.cleanup() }
        let missing = await Self.probe(noProgram).detect()
        #expect(missing.missing == .krunkit && missing.brewPath != nil)
        let noLima = Tools(["krunkit"]); defer { noLima.cleanup() }
        #expect(await Self.probe(noLima).detect().missing == .limaDriver)
    }

    /// The parsers: `limactl info`'s vmTypes, a version in a line, Colima's minimum.
    @Test func CASE_ENG_03_parsers() {
        #expect(EngineCapabilityProbe.vmTypes(fromLimaInfo: #"{"version":"2.3.0","vmTypes":["krunkit","qemu","vz"]}"#) == ["krunkit", "qemu", "vz"])
        #expect(EngineCapabilityProbe.vmTypes(fromLimaInfo: "not json").isEmpty)
        #expect(EngineCapabilityProbe.version(in: "krunkit 1.3.2\n") == "1.3.2")
        #expect(EngineCapabilityProbe.atLeast("0.10.3", (0, 10)) && EngineCapabilityProbe.atLeast("1.0.0", (0, 10)))
        #expect(!EngineCapabilityProbe.atLeast("0.9.9", (0, 10)) && EngineCapabilityProbe.atLeast("v0.10.0", (0, 10)))
    }

    /// A private run may stand in for the Mac (FAKE_HOST_ARCH, FAKE_HOST_MACOS); the person's real run never reads them.
    @Test func CASE_ENG_04_hostKnobsOnlyOnAPrivateRun() {
        let fake = EngineCapabilityProbe.Host.current(environment: ["DESK_NO_DEFAULT_COLIMA": "1", "FAKE_HOST_ARCH": "x86_64", "FAKE_HOST_MACOS": "13"])
        #expect(fake == .init(appleSilicon: false, macOSMajor: 13))
        let real = EngineCapabilityProbe.Host.current(environment: ["FAKE_HOST_ARCH": "x86_64", "FAKE_HOST_MACOS": "13"])
        #expect(real.macOSMajor == ProcessInfo.processInfo.operatingSystemVersion.majorVersion)
    }

    /// `--vm-type krunkit --mount-type sshfs` without `--vz-rosetta` (the only mount type Colima 0.10.3 starts krunkit with); vz keeps Rosetta.
    @Test func CASE_ENG_05_krunkitStartFlagsDropRosetta() {
        let krunkit = MachineConfig.recommended(hostMemoryBytes: 16 << 30, engine: .eligible)
        let args = ColimaStartFlags.arguments(for: krunkit)
        #expect(args.contains("krunkit") && args[args.firstIndex(of: "--vm-type")! + 1] == "krunkit")
        #expect(!args.contains { $0.hasPrefix("--vz-rosetta") } && args[args.firstIndex(of: "--mount-type")! + 1] == "sshfs")
        let vz = MachineConfig.recommended(hostMemoryBytes: 16 << 30, vmType: .vz, engine: .eligible)
        #expect(ColimaStartFlags.arguments(for: vz).contains("--vz-rosetta=true"))
    }

    /// Over the fake binaries (fake-colima answering as limactl, krunkit and brew): eligible; FAKE_KRUNKIT=missing reads not installed; the fake
    /// `brew install krunkit` prints Homebrew's lines and makes it eligible; a krunkit create runs and lists krunkit.
    @Test(.enabled(if: ColimaIntegrationTests.built, "build the fakes first"))
    func CASE_ENG_06_overTheFakeTools() async throws {
        let home = "/tmp/dk-eng-it-\(UUID().uuidString.prefix(8).lowercased())"
        defer { try? FileManager.default.removeItem(atPath: home) }
        let bin = home + "/bin"
        try FileManager.default.createDirectory(atPath: bin, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(atPath: home + "/docker", withIntermediateDirectories: true)
        let fake = ColimaIntegrationTests.binDir.appending(path: "fake-colima").path(percentEncoded: false)
        for tool in ["colima", "limactl", "krunkit", "brew"] { try FileManager.default.createSymbolicLink(atPath: bin + "/" + tool, withDestinationPath: fake) }
        var env = ["PATH": bin + ":/usr/bin:/bin", "COLIMA_HOME": home + "/colima", "DOCKER_CONFIG": home + "/docker", "FAKE_COLIMA_SPEED": "fast",
                   "COLIMA_PATH": bin + "/colima", "DESK_NO_DEFAULT_COLIMA": "1", "FAKE_HOST_ARCH": "arm64", "FAKE_HOST_MACOS": "15",
                   "FAKE_DOCKERD_PATH": ColimaIntegrationTests.binDir.appending(path: "fake-dockerd").path(percentEncoded: false)]
        func probe() -> EngineCapabilityProbe {
            let cli = ColimaCLI(override: bin + "/colima", environment: env)
            return EngineCapabilityProbe(environment: env, colimaExecutable: { URL(filePath: bin + "/colima") }, colimaVersion: { try? await cli.version() })
        }
        #expect(await probe().detect().isEligible)
        env["FAKE_KRUNKIT"] = "missing"
        let missing = await probe().detect()
        #expect(missing.missing == .krunkit && missing.brewPath == bin + "/brew")
        var lines: [String] = []
        for try await line in KrunkitInstaller.run(brew: URL(filePath: bin + "/brew"), environment: env) { lines.append(line) }
        #expect(lines.first == "==> Tapping slp/krunkit" && lines.last?.contains("krunkit/1.3.2") == true)
        #expect(await probe().detect().isEligible)
        let cli = ColimaCLI(override: bin + "/colima", environment: env)
        var virtiofs = MachineConfig(name: "lite9p", vmType: .krunkit, mountType: .virtiofs)
        virtiofs.memoryGiB = 2
        await #expect(throws: DeskError.self) { try await cli.start(config: virtiofs) { _ in } }
        try await cli.start(config: MachineConfig.recommended(name: "lite", hostMemoryBytes: 16 << 30, activate: false, engine: .eligible)) { _ in }
        #expect(try await cli.list().first { $0.name == "lite" }?.vmType == .krunkit)
        try await cli.delete("lite", withData: true) { _ in }
        env["FAKE_HOST_MACOS"] = "13"
        #expect(await probe().detect().missing == .macOS)
    }
}
