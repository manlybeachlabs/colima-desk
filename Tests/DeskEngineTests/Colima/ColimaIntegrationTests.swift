import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// The adapter against the running fakes. Needs `fake-colima` (FND-T3): set `COLIMA_PATH` to it and `COLIMA_HOME` to a private folder
/// (`source Scripts/fake/env.sh b-colima busy-20` does both). Without them the tests record nothing and pass (FAKE-GAP: until the fakes land).
@Suite struct ColimaIntegrationTests {
    static var fake: ColimaCLI? {
        let env = ProcessInfo.processInfo.environment
        guard let path = env["COLIMA_PATH"], FileManager.default.isExecutableFile(atPath: path),
              let home = env["COLIMA_HOME"], home.hasPrefix("/tmp/dk-") else { return nil }
        return ColimaCLI(override: path, environment: env)
    }

    @Test func CASE_COLIMA_01_integrationListAndStatus() async throws {
        guard let cli = Self.fake else { return }
        let machines = try await cli.list()
        #expect(machines.contains { $0.name == "default" })
        let status = try await cli.status("default")
        #expect(status.name == "default")
        #expect(try await cli.version().isEmpty == false)
    }

    @Test func CASE_COLIMA_08_integrationLifecycle() async throws {
        guard let cli = Self.fake else { return }
        let lines = Lines()
        try await cli.start(config: MachineConfig(name: "itest", cpus: 2, memoryGiB: 2, diskGiB: 20)) { lines.add($0) }
        #expect(try await cli.status("itest").status == .running)
        try await cli.stop("itest", force: false) { _ in }
        #expect(try await cli.status("itest").status == .stopped)
        try await cli.delete("itest", withData: true) { _ in }
        await #expect(throws: DeskError.self) { try await cli.status("itest") }
    }
}
