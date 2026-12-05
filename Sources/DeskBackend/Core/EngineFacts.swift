import DeskEngine
import DeskKit
import Foundation

/// Engine facts and disk use of one engine (`GET /info`, `/version`, `/system/df`). No area adapter owns these two calls, so the
/// backend reads them itself over the shared transport; pure decoding in `EngineFacts.engineInfo` and `diskUsage` (tested on golden JSON).
public enum EngineFacts {
    struct Info: Decodable {
        var ServerVersion: String?
        var OperatingSystem: String?
        var KernelVersion: String?
        var Containers: Int?
        var ContainersRunning: Int?
        var Images: Int?
    }

    struct Version: Decodable {
        var ApiVersion: String?
    }

    struct DF: Decodable {
        struct Image: Decodable { var Size: Int64?; var Containers: Int? }
        struct ContainerUse: Decodable { var SizeRw: Int64?; var State: String? }
        struct VolumeUse: Decodable {
            struct Usage: Decodable { var Size: Int64?; var RefCount: Int? }
            var UsageData: Usage?
        }
        struct Cache: Decodable { var Size: Int64?; var InUse: Bool? }
        var Images: [Image]?
        var Containers: [ContainerUse]?
        var Volumes: [VolumeUse]?
        var BuildCache: [Cache]?
    }

    public static func engineInfo(info: Data, version: Data) throws -> EngineInfo {
        let decoder = JSONDecoder()
        let i = try decoder.decode(Info.self, from: info)
        let v = try? decoder.decode(Version.self, from: version)
        return EngineInfo(version: i.ServerVersion ?? "", apiVersion: v?.ApiVersion ?? "", os: i.OperatingSystem ?? "", kernel: i.KernelVersion ?? "",
                          containers: i.Containers ?? 0, running: i.ContainersRunning ?? 0, images: i.Images ?? 0)
    }

    /// Sizes by kind; reclaimable = unused images, stopped containers' layers, unused volumes and build cache not in use.
    public static func diskUsage(_ data: Data) throws -> DiskUsage {
        let df = try JSONDecoder().decode(DF.self, from: data)
        let images = df.Images ?? []
        let containers = df.Containers ?? []
        let volumes = df.Volumes ?? []
        let cache = df.BuildCache ?? []
        let reclaimable = images.filter { ($0.Containers ?? 0) <= 0 }.reduce(0) { $0 + max($1.Size ?? 0, 0) }
            + containers.filter { $0.State != "running" }.reduce(0) { $0 + max($1.SizeRw ?? 0, 0) }
            + volumes.filter { ($0.UsageData?.RefCount ?? 0) <= 0 }.reduce(0) { $0 + max($1.UsageData?.Size ?? 0, 0) }
            + cache.filter { $0.InUse != true }.reduce(0) { $0 + max($1.Size ?? 0, 0) }
        return DiskUsage(imagesBytes: images.reduce(0) { $0 + max($1.Size ?? 0, 0) },
                         containersBytes: containers.reduce(0) { $0 + max($1.SizeRw ?? 0, 0) },
                         volumesBytes: volumes.reduce(0) { $0 + max($1.UsageData?.Size ?? 0, 0) },
                         buildCacheBytes: cache.reduce(0) { $0 + max($1.Size ?? 0, 0) },
                         reclaimableBytes: reclaimable)
    }

    static func read(_ engine: DockerEngine, _ suffix: String) async throws -> Data {
        Data(try await engine.send("GET", suffix, allowed: [200]).body)
    }
}

extension LiveDockerPort {
    public func info() async throws -> EngineInfo {
        let info = try await EngineFacts.read(engine, "/info")
        let version = (try? await EngineFacts.read(engine, "/version")) ?? Data("{}".utf8)
        return try EngineFacts.engineInfo(info: info, version: version)
    }

    public func diskUsage() async throws -> DiskUsage {
        try EngineFacts.diskUsage(try await EngineFacts.read(engine, "/system/df"))
    }
}
