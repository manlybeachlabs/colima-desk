import Foundation
import Testing
@testable import DeskEngine

/// The real process runner against children that ignore SIGTERM (CASE-COLIMA-15).
@Suite struct ColimaRunnerTests {
    static let sh = URL(filePath: "/bin/sh")
    static let stubborn = ["-c", "trap '' TERM; sleep 8"]

    @Test func CASE_COLIMA_15_timeoutKillsAChildThatIgnoresTerm() async throws {
        let runner = FoundationProcessRunner(eofGracePeriod: .milliseconds(200), killGracePeriod: .milliseconds(300))
        let started = ContinuousClock.now
        await #expect(throws: ProcessRunnerError.timedOut) {
            _ = try await runner.run(executable: Self.sh, arguments: Self.stubborn, environment: [:], timeout: .seconds(1), onStderrLine: nil)
        }
        #expect(ContinuousClock.now - started < .seconds(4))
    }

    @Test func CASE_COLIMA_15_cancelKillsAChildThatIgnoresTerm() async throws {
        let runner = FoundationProcessRunner(eofGracePeriod: .milliseconds(200), killGracePeriod: .milliseconds(300))
        let started = ContinuousClock.now
        let task = Task { try await runner.run(executable: Self.sh, arguments: Self.stubborn, environment: [:], timeout: nil, onStderrLine: nil) }
        try await Task.sleep(for: .milliseconds(500))
        task.cancel()
        await #expect(throws: CancellationError.self) { _ = try await task.value }
        #expect(ContinuousClock.now - started < .seconds(4))
    }
}
