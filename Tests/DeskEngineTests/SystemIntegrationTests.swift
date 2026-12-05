import DeskEngine
import DeskKit
import Foundation
import Testing

/// Runs the adapter on the private homes of the running fakes (`source Scripts/fake/env.sh b-system busy-20`): DOCKER_CONFIG and
/// KUBECONFIG must point into /tmp/dk-*. Without them (or on the person's real folders) the test does nothing.
@Suite struct SystemIntegrationTests {
    static var inFakeEnv: Bool { HostEnvironment.current.dockerConfigDirectory.hasPrefix("/tmp/dk-") }

    /// Reads as skipped (not passed) outside a fake env; the gate runs it inside one.
    @Test(.enabled(if: SystemIntegrationTests.inFakeEnv, "needs the fakes: source Scripts/fake/env.sh <id> busy-20"))
    func context_settings_engine_S03_integration_switchOnFakeHomes() async throws {
        let environment = HostEnvironment.current
        let suite = TestDefaults.newSuite()
        defer { TestDefaults.erase(suite) }
        let adapter = SystemAdapter(environment: environment, settingsSuite: suite, loginItem: NoLoginItem())
        let contexts = try await adapter.dockerContexts()
        #expect(contexts.contains { $0.name == "default" })
        let original = contexts.first(where: \.isCurrent)?.name ?? "default"
        #expect(contexts.count >= 2, "a running machine has its Colima context")   // switching default to default would prove nothing
        for context in contexts {
            try await adapter.useDockerContext(context.name)
            #expect(try await adapter.dockerContexts().first(where: \.isCurrent)?.name == context.name)
        }
        try await adapter.useDockerContext(original)
        if environment.kubeConfigFiles.allSatisfy({ $0.hasPrefix("/tmp/dk-") }) {
            for context in try await adapter.kubeContexts() {
                try await adapter.useKubeContext(context.name)
                #expect(try await adapter.kubeContexts().first(where: \.isCurrent)?.name == context.name)
            }
        }
    }
}

private struct NoLoginItem: LoginItemControlling {
    func status() async -> LoginItemStatus { .disabled }
    func setEnabled(_ enabled: Bool) async throws {}
}
