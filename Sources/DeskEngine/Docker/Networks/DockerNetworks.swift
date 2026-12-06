import DeskKit
import Foundation

/// Networks of one engine: list, inspect, create, remove, prune.
public struct DockerNetworks: Sendable {
    let engine: DockerEngine

    public init(engine: DockerEngine) {
        self.engine = engine
    }

    public func networks() async throws -> [Network] {
        let list = try await fetch([Item].self, "/networks")
        // The list leaves out the attached containers on some engines; the inspect answer always has them.
        let result = try await withThrowingTaskGroup(of: Network?.self) { group in
            for item in list {
                group.addTask {
                    do { return try await self.inspect(item.id) } catch let error as DeskError where error.code == .networkNotFound {
                        return nil // removed between the list and the inspect
                    }
                }
            }
            var found: [Network] = []
            for try await network in group { if let network { found.append(network) } }
            return found
        }
        return result.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    /// One network by id, name or id prefix.
    public func inspect(_ idOrName: String) async throws -> Network {
        do {
            return try await fetch(Item.self, "/networks/\(DockerEngine.escape(idOrName))").network
        } catch let error as DeskError where error.code == .networkNotFound {
            throw DeskError(.networkNotFound, "Network \(idOrName) not found", recovery: "Run cdesk networks ls to see the networks")
        }
    }

    public func createNetwork(_ name: String, driver: String) async throws -> Network {
        try await createNetwork(NetworkCreateSpec(name: name, driver: driver))
    }

    /// New Network: `EnableIPv6` always sent; `IPAM.Config[0].Subnet` only when a subnet is given (else Docker picks one).
    public func createNetwork(_ spec: NetworkCreateSpec) async throws -> Network {
        let response = try await engine.postJSON("/networks/create", body: CreateBody(spec), allowed: [201])
        let created = try JSONDecoder().decode(CreatedBody.self, from: Data(response.body))
        return try await inspect(created.id)
    }

    public func removeNetwork(_ id: String) async throws {
        if ["bridge", "host", "none"].contains(id) {
            throw DeskError(.invalidInput, "\"\(id)\" comes with Docker and cannot be removed")
        }
        let target = try await inspect(id)
        if target.isBuiltIn {
            throw DeskError(.invalidInput, "\"\(target.name)\" comes with Docker and cannot be removed")
        }
        do {
            _ = try await engine.send("DELETE", "/networks/\(DockerEngine.escape(target.id))", allowed: [204])
        } catch let error as DeskError where error.message.contains("active endpoints") {
            // The engine answers 403 for a network with containers attached; in product words that is "in use", naming the containers
            // (never the engine's text with its 64-character id).
            let users = (try? await inspect(target.id))?.containers ?? target.containers
            throw DeskError(.inUse, Self.inUseSentence(target.name, users: users), recovery: "Stop or disconnect the containers on this network first")
        }
    }

    /// "Network shop_default is in use by shop-web-1, shop-db-1 and 3 more" (a name list is cut after three).
    static func inUseSentence(_ name: String, users: [String]) -> String {
        let sorted = users.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
        switch sorted.count {
        case 0: return "Network \(name) is in use by a container"
        case 1...3: return "Network \(name) is in use by \(sorted.joined(separator: ", "))"
        default: return "Network \(name) is in use by \(sorted.prefix(3).joined(separator: ", ")) and \(sorted.count - 3) more"
        }
    }

    public func pruneNetworks() async throws -> PruneResult {
        let response = try await engine.send("POST", "/networks/prune", allowed: [200])
        let result = try JSONDecoder().decode(PruneBody.self, from: Data(response.body))
        return PruneResult(deleted: result.networksDeleted ?? [], reclaimedBytes: 0)
    }

    /// GET and decode with the explicit keys of the payload structs (the engine's shared decoder renames keys).
    private func fetch<T: Decodable>(_ type: T.Type, _ suffix: String) async throws -> T {
        let response = try await engine.send("GET", suffix, allowed: [200])
        do {
            return try JSONDecoder().decode(type, from: Data(response.body))
        } catch {
            throw DeskError.invalidResponse("\(suffix): \(error)")
        }
    }

    // MARK: Payloads

    struct CreateBody: Encodable {
        struct IPAM: Encodable {
            struct Config: Encodable {
                let subnet: String
                enum CodingKeys: String, CodingKey { case subnet = "Subnet" }
            }
            let config: [Config]
            enum CodingKeys: String, CodingKey { case config = "Config" }
        }
        let name: String
        let driver: String
        let enableIPv6: Bool
        let ipam: IPAM?
        enum CodingKeys: String, CodingKey { case name = "Name", driver = "Driver", enableIPv6 = "EnableIPv6", ipam = "IPAM" }

        init(_ spec: NetworkCreateSpec) {
            name = spec.name
            driver = spec.driver.isEmpty ? "bridge" : spec.driver
            enableIPv6 = spec.ipv6
            ipam = spec.subnet.map { IPAM(config: [IPAM.Config(subnet: $0)]) }
        }
    }

    struct CreatedBody: Decodable {
        let id: String
        enum CodingKeys: String, CodingKey { case id = "Id" }
    }

    struct PruneBody: Decodable {
        let networksDeleted: [String]?
        enum CodingKeys: String, CodingKey { case networksDeleted = "NetworksDeleted" }
    }

    struct Item: Decodable {
        struct IPAM: Decodable {
            struct Config: Decodable {
                let subnet: String?
                let gateway: String?
                enum CodingKeys: String, CodingKey { case subnet = "Subnet", gateway = "Gateway" }
            }
            let config: [Config]?
            enum CodingKeys: String, CodingKey { case config = "Config" }
        }
        struct Attached: Decodable {
            let name: String?
            enum CodingKeys: String, CodingKey { case name = "Name" }
        }
        let id: String
        let name: String
        let driver: String?
        let scope: String?
        let created: String?
        let `internal`: Bool?
        let ipam: IPAM?
        let containers: [String: Attached]?
        let labels: [String: String]?
        enum CodingKeys: String, CodingKey {
            case id = "Id", name = "Name", driver = "Driver", scope = "Scope", created = "Created", `internal` = "Internal"
            case ipam = "IPAM", containers = "Containers", labels = "Labels"
        }

        var network: Network {
            // IPv4 first: the subnet people recognise.
            let configs = ipam?.config ?? []
            let first = configs.first { ($0.subnet ?? "").contains(".") } ?? configs.first
            return Network(id: id, name: name, driver: driver ?? "bridge", scope: scope ?? "local",
                           subnet: first?.subnet, gateway: first?.gateway, internal: `internal` ?? false,
                           containers: (containers ?? [:]).values.compactMap(\.name).sorted(),
                           created: VolnetDates.parse(created), labels: labels ?? [:])
        }
    }
}
