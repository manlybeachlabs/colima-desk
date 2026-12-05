import Foundation
import Testing
@testable import DeskEngine

/// kube-engine S24: `wait()` of a running kubectl returns even when another Process's timeout task is cancelled meanwhile (b-fix-1).
@Suite struct KubeRunnerWaitTests {
    @Test func S24_waitReturnsAfterAnotherRunnersTimeoutIsCancelled() async throws {
        let command = try SystemRunningCommand("/bin/sleep", ["1"], [:])
        let runner = FoundationProcessRunner()
        let other = Task {
            try await runner.run(executable: URL(fileURLWithPath: "/bin/sleep"), arguments: ["5"], environment: [:], timeout: .seconds(30), onStderrLine: nil)
        }
        try await Task.sleep(for: .milliseconds(200))
        other.cancel()
        let status = try await withThrowingTaskGroup(of: Int32?.self) { group in
            group.addTask { await command.wait() }
            group.addTask { try await Task.sleep(for: .seconds(8)); return nil }
            let first = try await group.next() ?? nil
            group.cancelAll()
            return first
        }
        #expect(status == 0)
        _ = try? await other.value
        // Asking again after the exit answers at once.
        #expect(await command.wait() == 0)
    }
}
