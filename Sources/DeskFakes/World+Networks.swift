import DeskKit
import Foundation

// Networks: bridge, host, none and shop_default in busy-20 (plus one per Compose project in compose-3).
extension World {
    static func busyNetworks(_ containers: [Container]) -> [Network] {
        func members(_ name: String) -> [String] { containers.filter { $0.networks.contains(name) }.map(\.name) }
        var networks = [
            Network(id: Fake.id("bridge"), name: "bridge", driver: "bridge", subnet: "172.17.0.0/16", gateway: "172.17.0.1", containers: members("bridge"), created: Fake.ago(86_400 * 60)),
            Network(id: Fake.id("host"), name: "host", driver: "host", created: Fake.ago(86_400 * 60)),
            Network(id: Fake.id("none"), name: "none", driver: "null", created: Fake.ago(86_400 * 60)),
        ]
        let projects = Set(containers.compactMap(\.composeProject)).sorted()
        // busy-20 has four networks: the three built-in ones and shop's; compose-3 has one per project.
        let keep = containers.contains(where: { $0.composeProject == nil }) ? Array(projects.filter { $0 == "shop" }) : projects
        for (offset, project) in keep.enumerated() {
            let name = "\(project)_default"
            networks.append(Network(id: Fake.id(name), name: name, driver: "bridge", subnet: "172.\(18 + offset).0.0/16", gateway: "172.\(18 + offset).0.1",
                                    containers: members(name), created: Fake.ago(86_400 * 7), labels: ["com.docker.compose.project": project, "com.docker.compose.network": "default"]))
        }
        return networks
    }

    func listNetworks(_ machine: String) throws -> [Network] {
        machines[try running(machine)].networks
    }

    func createNetwork(_ machine: String, _ name: String, driver: String) throws -> Network {
        let m = try running(machine)
        guard !name.isEmpty else { throw DeskError(.invalidInput, "A network needs a name") }
        guard !machines[m].networks.contains(where: { $0.name == name }) else { throw DeskError(.invalidInput, "A network named \(name) exists") }
        let network = Network(id: Fake.id(name), name: name, driver: driver, subnet: "172.\(30 + machines[m].networks.count).0.0/16", created: Fake.epoch)
        machines[m].networks.append(network)
        return network
    }

    func removeNetwork(_ machine: String, _ id: String) throws {
        let m = try running(machine)
        guard let i = machines[m].networks.firstIndex(where: { $0.id == id || $0.name == id }) else { throw DeskError(.networkNotFound, "No network \(id)") }
        let network = machines[m].networks[i]
        if network.isBuiltIn { throw DeskError(.invalidInput, "\(network.name) is a built-in network and cannot be removed") }
        if !network.containers.isEmpty { throw DeskError(.inUse, "Network \(network.name) has containers attached", recovery: "Stop or disconnect them first") }
        machines[m].networks.remove(at: i)
    }

    func pruneNetworks(_ machine: String) throws -> PruneResult {
        let m = try running(machine)
        let gone = machines[m].networks.filter { !$0.isBuiltIn && $0.containers.isEmpty }
        machines[m].networks.removeAll { network in gone.contains(where: { $0.id == network.id }) }
        return PruneResult(deleted: gone.map(\.name))
    }
}

extension NetworksClient {
    public static func fake(_ world: World) -> Self {
        NetworksClient(
            list: { try await world.listNetworks($0) },
            create: { try await world.createNetwork($0, $1, driver: $2) }, createWithSpec: { try await world.createNetwork($0, spec: $1) },
            remove: { try await world.removeNetwork($0, $1) },
            prune: { try await world.pruneNetworks($0) }
        )
    }
}
