import DeskKit
import Foundation

extension NetworksClient {
    /// The live NetworksClient on the machine's Docker socket; prune runs as an operation of the machine.
    public static func live(backend: Backend) -> Self {
        NetworksClient(
            list: { machine in
                let port = try await backend.dockerPort(machine)
                let networks = try await deskErrors { try await port.networks() }
                await backend.store.setNetworks(networks, of: machine)
                return networks
            },
            create: { machine, name, driver in
                let port = try await backend.dockerPort(machine)
                let network = try await deskErrors { try await port.createNetwork(name, driver: driver.isEmpty ? "bridge" : driver) }
                await backend.refreshNetworks(machine)
                return network
            },
            createWithSpec: { machine, spec in
                let port = try await backend.dockerPort(machine)
                var spec = spec
                if spec.driver.isEmpty { spec.driver = "bridge" }
                let network = try await deskErrors { [spec] in try await port.createNetwork(spec) }
                await backend.refreshNetworks(machine)
                return network
            },
            remove: { machine, id in
                let port = try await backend.dockerPort(machine)
                try await deskErrors { try await port.removeNetwork(id) }
                await backend.refreshNetworks(machine)
            },
            prune: { machine in
                let port = try await backend.dockerPort(machine)
                let result = try await backend.queue.run(.prune, machine: machine, subject: "networks") { report in
                    let result = try await port.pruneNetworks()
                    report.line("Removed \(result.deleted.count) networks")
                    return result
                }
                await backend.refreshNetworks(machine)
                return result
            }
        )
    }
}
