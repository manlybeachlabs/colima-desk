import DeskKit
import Foundation

// T7: docker commands stay with the machine the person chose, across its stop, start, restart and edit.
extension Backend {
    /// A start, restart or edit of `name` passes `--activate=true` only when it is the chosen machine.
    func activates(_ name: String) async -> Bool {
        DockerChoice.activates(name, chosen: await system?.dockerChoice())
    }

    /// After Colima says done with `--activate=true`: when docker's current context is not the machine's, switch it (and kubectl when the
    /// machine has a Kubernetes context) and say so in the operation's lines (operations.log).
    func ensureCurrent(_ name: String, report: OperationReporter) async {
        guard let system else { return }
        let context = DockerContextNaming.contextName(of: name)
        guard let contexts = try? await system.dockerContexts(), contexts.contains(where: { $0.name == context }) else { return }
        if contexts.first(where: \.isCurrent)?.name == context { return }
        do {
            try await system.useDockerContext(context)
            if (try? await system.kubeContexts().contains(where: { $0.name == context })) == true { try? await system.useKubeContext(context) }
            report.line("docker commands → \(name) (switched by Colima Desk after the start)")
        } catch {
            report.line("docker commands could not be switched to \(name): \(DeskError.wrap(error).message)")
        }
    }

    /// After the chosen machine stops: Colima removed its Docker context (docker would fall back to /var/run/docker.sock, another engine).
    /// Write it back and keep it current, so docker commands fail to connect until the machine runs again.
    func keepChosenContext(_ name: String, report: OperationReporter) async {
        guard let system, DockerChoice.activates(name, chosen: await system.dockerChoice()) else { return }
        do {
            try await system.restoreColimaContext(name)
            report.line("docker commands → \(name) (kept while it is stopped)")
        } catch {
            report.line("docker context of \(name) could not be kept: \(DeskError.wrap(error).message)")
        }
    }
}
