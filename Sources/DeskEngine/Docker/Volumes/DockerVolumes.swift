import DeskKit
import Foundation

/// Volumes of one engine: list (with sizes from `/system/df` and users from the containers), create, remove, prune.
public struct DockerVolumes: Sendable {
    let engine: DockerEngine

    public init(engine: DockerEngine) {
        self.engine = engine
    }

    public func volumes() async throws -> [Volume] {
        async let listing = fetch(VolumeList.self, "/volumes")
        async let usage = fetch(DiskUsagePayload.self, "/system/df?type=volume")
        async let containers = fetch([ContainerMounts].self, "/containers/json?all=true")
        let (list, df, all) = try await (listing, usage, containers)
        var sizes: [String: Int64] = [:]
        for item in df.volumes ?? [] {
            if let size = item.usageData?.size, size >= 0 { sizes[item.name] = size }
        }
        var users: [String: [String]] = [:]
        for container in all {
            let name = container.names?.first.map { $0.hasPrefix("/") ? String($0.dropFirst()) : $0 } ?? String((container.id ?? "").prefix(12))
            for mount in container.mounts ?? [] where mount.type == "volume" {
                if let volume = mount.name, !(users[volume]?.contains(name) ?? false) { users[volume, default: []].append(name) }
            }
        }
        return (list.volumes ?? []).map { item in
            Volume(name: item.name, driver: item.driver ?? "local", mountpoint: item.mountpoint ?? "",
                   created: VolnetDates.parse(item.createdAt), sizeBytes: sizes[item.name],
                   usedBy: (users[item.name] ?? []).sorted(), labels: item.labels ?? [:])
        }.sorted { $0.name < $1.name }
    }

    public func createVolume(_ name: String) async throws -> Volume {
        let response = try await engine.postJSON("/volumes/create", body: CreateBody(name: name), allowed: [201])
        let item = try JSONDecoder().decode(VolumeItem.self, from: Data(response.body))
        return Volume(name: item.name, driver: item.driver ?? "local", mountpoint: item.mountpoint ?? "",
                      created: VolnetDates.parse(item.createdAt), sizeBytes: 0, usedBy: [], labels: item.labels ?? [:])
    }

    /// Removing or pruning big volumes may take minutes; past the default 30 s the app would call it a timeout while the engine keeps deleting.
    static let longTimeout: Duration = .seconds(600)

    public func removeVolume(_ name: String, force: Bool) async throws {
        do {
            _ = try await engine.send("DELETE", "/volumes/\(DockerEngine.escape(name))\(force ? "?force=true" : "")", allowed: [204], timeout: Self.longTimeout)
        } catch let error as DeskError where error.code == .inUse {
            throw DeskError(.inUse, "Volume \(name) is in use by \(await usersOf(name))", recovery: "Stop and remove those containers, or remove with --force")
        } catch let error as DeskError where error.code == .volumeNotFound {
            throw DeskError(.volumeNotFound, "Volume \(name) not found", recovery: "Run cdesk volumes ls to see the volumes")
        }
    }

    public func pruneVolumes() async throws -> PruneResult {
        // Since API 1.42 the engine prunes only anonymous volumes unless `all` is set; "unused volumes" means named ones too.
        let response = try await engine.send("POST", "/volumes/prune?filters=%7B%22all%22%3A%5B%22true%22%5D%7D", allowed: [200], timeout: Self.longTimeout)
        let result = try JSONDecoder().decode(PruneBody.self, from: Data(response.body))
        return PruneResult(deleted: result.volumesDeleted ?? [], reclaimedBytes: result.spaceReclaimed ?? 0)
    }

    /// Names of the containers that mount a volume (for the in-use message); falls back to "a container".
    private func usersOf(_ volume: String) async -> String {
        guard let all = try? await fetch([ContainerMounts].self, "/containers/json?all=true") else { return "a container" }
        var names: [String] = []
        for container in all where (container.mounts ?? []).contains(where: { $0.type == "volume" && $0.name == volume }) {
            names.append(container.names?.first.map { $0.hasPrefix("/") ? String($0.dropFirst()) : $0 } ?? String((container.id ?? "").prefix(12)))
        }
        return names.isEmpty ? "a container" : names.sorted().joined(separator: ", ")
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
        let name: String
        enum CodingKeys: String, CodingKey { case name = "Name" }
    }

    struct VolumeItem: Decodable {
        let name: String
        let driver: String?
        let mountpoint: String?
        let createdAt: String?
        let labels: [String: String]?
        enum CodingKeys: String, CodingKey { case name = "Name", driver = "Driver", mountpoint = "Mountpoint", createdAt = "CreatedAt", labels = "Labels" }
    }

    struct VolumeList: Decodable {
        let volumes: [VolumeItem]?
        enum CodingKeys: String, CodingKey { case volumes = "Volumes" }
    }

    struct DiskUsagePayload: Decodable {
        struct Item: Decodable {
            struct Usage: Decodable {
                let size: Int64?
                enum CodingKeys: String, CodingKey { case size = "Size" }
            }
            let name: String
            let usageData: Usage?
            enum CodingKeys: String, CodingKey { case name = "Name", usageData = "UsageData" }
        }
        let volumes: [Item]?
        enum CodingKeys: String, CodingKey { case volumes = "Volumes" }
    }

    struct ContainerMounts: Decodable {
        struct Mount: Decodable {
            let type: String?
            let name: String?
            enum CodingKeys: String, CodingKey { case type = "Type", name = "Name" }
        }
        let id: String?
        let names: [String]?
        let mounts: [Mount]?
        enum CodingKeys: String, CodingKey { case id = "Id", names = "Names", mounts = "Mounts" }
    }

    struct PruneBody: Decodable {
        let volumesDeleted: [String]?
        let spaceReclaimed: Int64?
        enum CodingKeys: String, CodingKey { case volumesDeleted = "VolumesDeleted", spaceReclaimed = "SpaceReclaimed" }
    }
}

/// RFC 3339 dates of the Engine API, with or without fractions.
enum VolnetDates {
    static func parse(_ text: String?) -> Date {
        guard let text else { return Date(timeIntervalSince1970: 0) }
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = fractional.date(from: text) { return date }
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        if let date = plain.date(from: text) { return date }
        // Nanosecond fractions (9 digits) are refused by the formatter: cut to milliseconds.
        let cut = text.replacingOccurrences(of: #"(\.\d{3})\d+"#, with: "$1", options: .regularExpression)
        if cut != text, let date = fractional.date(from: cut) { return date }
        return Date(timeIntervalSince1970: 0)
    }
}
