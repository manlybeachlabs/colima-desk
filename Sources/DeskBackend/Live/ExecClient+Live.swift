import DeskKit
import Foundation

extension ExecClient {
    /// The live ExecClient: a TTY process in a container (Docker exec) or a shell in the machine (`colima ssh`).
    public static func live(backend: Backend) -> Self {
        ExecClient(
            container: { machine, id, command, size in
                let port = try await backend.dockerPort(machine)
                return try await deskErrors { try await port.exec(id, command: command.isEmpty ? ["/bin/sh"] : command, size: size) }
            },
            machine: { name, size in
                let colima = try await backend.colimaPort()
                let machine = try await backend.machine(name)
                guard machine.status == .running else { throw DeskError.machineNotRunning(name) }
                return try await deskErrors { try await colima.shell(name, size: size) }
            }
        )
    }
}
