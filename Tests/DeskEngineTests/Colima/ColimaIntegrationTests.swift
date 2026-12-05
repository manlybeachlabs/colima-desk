import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// The adapter against the real `fake-colima` process, which the test starts itself in a private `/tmp/dk-*` home (no env needed, so the gate runs it).
/// It is skipped, and shows as skipped, only when the fake binaries are not built.
@Suite struct ColimaIntegrationTests {
    static let binDir: URL = {
        if let d = ProcessInfo.processInfo.environment["FAKE_BIN_DIR"] { return URL(filePath: d) }
        return URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appending(path: ".build/debug")
    }()
    static let built = FileManager.default.isExecutableFile(atPath: binDir.appending(path: "fake-colima").path(percentEncoded: false))
        && FileManager.default.isExecutableFile(atPath: binDir.appending(path: "fake-dockerd").path(percentEncoded: false))

    struct Home {
        let dir: String
        let cli: ColimaCLI
        init() {
            dir = "/tmp/dk-colima-it-\(UUID().uuidString.prefix(8).lowercased())"
            let bin = ColimaIntegrationTests.binDir
            let env = ["PATH": "/usr/bin:/bin", "COLIMA_HOME": dir + "/colima", "DOCKER_CONFIG": dir + "/docker", "FAKE_COLIMA_SPEED": "fast",
                       "FAKE_DOCKERD_PATH": bin.appending(path: "fake-dockerd").path(percentEncoded: false)]
            try? FileManager.default.createDirectory(atPath: dir + "/docker", withIntermediateDirectories: true)
            cli = ColimaCLI(override: bin.appending(path: "fake-colima").path(percentEncoded: false), environment: env)
        }
        func cleanup() { try? FileManager.default.removeItem(atPath: dir) }
    }

    @Test(.enabled(if: ColimaIntegrationTests.built, "build the fakes first"))
    func CASE_COLIMA_01_integrationListAndStatus() async throws {
        let home = Home(); defer { home.cleanup() }
        #expect(try await home.cli.list().isEmpty)
        try await home.cli.start(config: MachineConfig(name: "itest", cpus: 2, memoryGiB: 2, diskGiB: 20)) { _ in }
        #expect(try await home.cli.list().contains { $0.name == "itest" })
        #expect(try await home.cli.status("itest").name == "itest")
        #expect(try await home.cli.version().isEmpty == false)
        try await home.cli.stop("itest", force: false) { _ in }
        try await home.cli.delete("itest", withData: true) { _ in }
    }

    @Test(.enabled(if: ColimaIntegrationTests.built, "build the fakes first"))
    func CASE_COLIMA_08_integrationLifecycle() async throws {
        let home = Home(); defer { home.cleanup() }
        let cli = home.cli
        let lines = Lines()
        try await cli.start(config: MachineConfig(name: "itest", cpus: 2, memoryGiB: 2, diskGiB: 20)) { lines.add($0) }
        #expect(try await cli.status("itest").status == .running)
        // Edit through the adapter: a changed CPU count lands, a fixed field is refused.
        var config = try await cli.config("itest")
        config.cpus = 3
        try await cli.start(config: config) { _ in }
        #expect(try await cli.list().first { $0.name == "itest" }?.cpus == 3)
        config.runtime = .containerd
        await #expect(throws: DeskError.self) { try await cli.start(config: config) { _ in } }
        let usage = try await cli.usage("itest")
        #expect(usage.diskTotalBytes == 20 << 30)
        try await cli.stop("itest", force: false) { _ in }
        #expect(try await cli.status("itest").status == .stopped)
        await #expect(throws: DeskError.machineNotRunning("itest")) { _ = try await cli.usage("itest") }
        try await cli.delete("itest", withData: true) { _ in }
        await #expect(throws: DeskError.self) { try await cli.status("itest") }
    }
}
