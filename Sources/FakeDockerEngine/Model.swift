import Foundation

public struct FakeLogLine: Codable {
    public var date: Date
    public var stream: UInt8 // 1 stdout, 2 stderr
    public var text: String
}

public struct FakePort: Codable {
    public var privatePort: Int
    public var publicPort: Int?
    public var type = "tcp"
    public var hostIP = "0.0.0.0"
}

public struct FakeMount: Codable {
    public var type: String // volume | bind
    public var name: String?
    public var source: String
    public var destination: String
}

public struct FakeContainer: Codable {
    public var id: String
    public var name: String
    public var image: String
    public var imageID: String
    public var cmd: [String]
    public var created: Date
    public var state: String // created running paused exited
    public var exitCode: Int = 0
    public var startedAt: Date?
    public var finishedAt: Date?
    public var labels: [String: String] = [:]
    public var env: [String] = []
    public var tty = false
    public var ports: [FakePort] = []
    public var networks: [String] = ["bridge"]
    public var mounts: [FakeMount] = []
    public var logs: [FakeLogLine] = []
    public var restartCount = 0
    /// healthy | unhealthy | starting; nil when the image has no health check.
    public var health: String?
    public var ip = "172.17.0.2"
    public var cpuSeed = 1
    public var memLimit: Int64 = 2_147_483_648
    public var sizeRw: Int64 = 0
    // New Container's fields (optional so a saved world from before them still loads).
    public var entrypoint: [String]?
    public var workingDir: String?
    /// no | always | unless-stopped | on-failure
    public var restartPolicy: String?
    /// `--rm`: the engine deletes the container once it stops.
    public var autoRemove: Bool?
    public var privileged: Bool?
    /// `linux/arm64` or `linux/amd64`; nil: the machine's own.
    public var platform: String?
}

public struct FakeImage: Codable {
    public var id: String
    public var tags: [String]
    public var digests: [String]
    public var created: Date
    public var size: Int64
    public var labels: [String: String] = [:]
    /// The image's architecture; nil: the machine's own (arm64).
    public var arch: String?
}

public struct FakeVolume: Codable {
    public var name: String
    public var created: Date
    public var labels: [String: String] = [:]
    public var size: Int64
}

public struct FakeNetwork: Codable {
    public var id: String
    public var name: String
    public var driver: String
    public var created: Date
    public var subnet: String
    public var gateway: String
    public var labels: [String: String] = [:]
    public var predefined = false
    public var ipv6: Bool?
}

public struct FakeEvent {
    public var type: String
    public var action: String
    public var id: String
    public var from: String?
    public var attributes: [String: String]
    public var time: Date
}

public struct FakeExec {
    public var id: String
    public var containerID: String
    public var cmd: [String]
    public var tty: Bool
    public var running = false
    public var exitCode: Int?
    public var width = 80
    public var height = 24
}
