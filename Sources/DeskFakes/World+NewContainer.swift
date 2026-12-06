import DeskKit
import Foundation

// New Container and New Network with Advanced fields (D-031: area A5's own file). The in-process world honours the spec:
// a missing image is pulled first (three progress lines), a taken name fails as the engine does, the new container is `created`.
extension World {
    /// Images the in-process world pretends to know on Docker Hub, with the ports they expose.
    static let knownExposedPorts: [String: [Int]] = ["nginx": [80], "postgres": [5432], "redis": [6379], "mysql": [3306], "httpd": [80], "node": [], "alpine": [], "ubuntu": []]

    func hasImage(_ machine: String, _ image: String) throws -> Bool {
        let m = try running(machine)
        let tag = image.contains(":") ? image : image + ":latest"
        return machines[m].images.contains { $0.tags.contains(tag) }
    }

    func addPulledImage(_ machine: String, _ image: String) throws {
        let m = try running(machine)
        let tag = image.contains(":") ? image : image + ":latest"
        guard !machines[m].images.contains(where: { $0.tags.contains(tag) }) else { return }
        machines[m].images.append(ContainerImage(id: "sha256:" + Fake.id(tag), tags: [tag], sizeBytes: 120_000_000, created: Fake.epoch))
    }

    func createContainer(_ machine: String, _ spec: ContainerCreateSpec) throws -> String {
        let m = try running(machine)
        let image = spec.image.contains(":") ? spec.image : spec.image + ":latest"
        let name = spec.name.flatMap { $0.isEmpty ? nil : $0 } ?? "fake_container_\(machines[m].containers.count + 1)"
        if machines[m].containers.contains(where: { $0.name == name }) {
            throw DeskError(.inUse, "A container named \(name) already exists", recovery: "Pick another name, or leave it empty")
        }
        let container = Container(id: Fake.id("new-" + name), name: name, image: image, state: .created, status: "Created", created: Fake.epoch,
                                  ports: spec.ports.map { PortBinding(hostPort: $0.hostPort, containerPort: $0.containerPort, proto: $0.proto) },
                                  networks: ["bridge"],
                                  mounts: spec.binds.map { ContainerMount(type: $0.source.hasPrefix("/") ? "bind" : "volume", source: $0.source, destination: $0.target, readOnly: $0.readOnly) })
        machines[m].containers.append(container)
        return container.id
    }

    nonisolated func createContainerStream(_ machine: String, _ spec: ContainerCreateSpec) -> AsyncThrowingStream<ContainerCreateStep, any Error> {
        stream { continuation in
            if try await !self.hasImage(machine, spec.image) {
                let total: Int64 = 120_000_000
                for part: Int64 in [1, 2, 3] {
                    continuation.yield(.pulling(PullProgress(layer: "a1b2c3", status: "Downloading", currentBytes: total * part / 3, totalBytes: total)))
                    await self.pause()
                }
                try await self.addPulledImage(machine, spec.image)
            }
            continuation.yield(.creating)
            let id = try await self.createContainer(machine, spec)
            continuation.yield(.created(id: id))
        }
    }

    func exposedPorts(_ machine: String, _ image: String) throws -> [ContainerCreateSpec.PortMapping] {
        _ = try running(machine)
        let repository = String(image.split(separator: ":").first ?? "").split(separator: "/").last.map(String.init) ?? image
        return (World.knownExposedPorts[repository] ?? []).map { ContainerCreateSpec.PortMapping(hostPort: $0, containerPort: $0) }
    }

    func createNetwork(_ machine: String, spec: NetworkCreateSpec) throws -> Network {
        var network = try createNetwork(machine, spec.name, driver: spec.driver)
        guard let subnet = spec.subnet else { return network }
        let m = try running(machine)
        network.subnet = subnet
        if let i = machines[m].networks.firstIndex(where: { $0.id == network.id }) { machines[m].networks[i] = network }
        return network
    }
}

extension ContainersClient {
    /// The fake world's client with New Container's calls (create, exposed ports) added.
    public static func fakeWithCreate(_ world: World) -> Self {
        var client = ContainersClient.fake(world)
        client.create = { world.createContainerStream($0, $1) }
        client.exposedPorts = { try await world.exposedPorts($0, $1) }
        return client
    }
}
