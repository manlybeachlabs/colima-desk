import Foundation

/// The state of a container as the Docker Engine reports it.
public enum ContainerState: String, Codable, Sendable, CaseIterable {
    case created, running, paused, restarting, removing, exited, dead

    public var isRunning: Bool { self == .running || self == .restarting }
}

/// The health check result of a container.
public enum ContainerHealth: String, Codable, Sendable, CaseIterable {
    case none, starting, healthy, unhealthy
}

/// A published port.
public struct PortBinding: Equatable, Hashable, Codable, Sendable {
    public var hostIP: String?
    public var hostPort: Int?
    public var containerPort: Int
    /// `tcp` or `udp`.
    public var proto: String

    public init(hostIP: String? = "0.0.0.0", hostPort: Int?, containerPort: Int, proto: String = "tcp") {
        self.hostIP = hostIP
        self.hostPort = hostPort
        self.containerPort = containerPort
        self.proto = proto
    }
}

/// A mount of a container (volume or bind).
public struct ContainerMount: Equatable, Hashable, Codable, Sendable {
    /// `volume`, `bind` or `tmpfs`.
    public var type: String
    /// Volume name or host path.
    public var source: String
    public var destination: String
    public var readOnly: Bool

    public init(type: String, source: String, destination: String, readOnly: Bool = false) {
        self.type = type
        self.source = source
        self.destination = destination
        self.readOnly = readOnly
    }
}

/// One container as the list shows it.
public struct Container: Identifiable, Equatable, Hashable, Codable, Sendable {
    /// Full container id.
    public var id: String
    /// Name without the leading slash.
    public var name: String
    /// Image reference, e.g. `nginx:1.27`.
    public var image: String
    public var state: ContainerState
    /// Docker's status text, e.g. `Up 2 hours`.
    public var status: String
    public var created: Date
    public var ports: [PortBinding]
    public var labels: [String: String]
    /// `com.docker.compose.project`.
    public var composeProject: String?
    /// `com.docker.compose.service`.
    public var composeService: String?
    public var health: ContainerHealth
    public var restarts: Int
    /// Network names.
    public var networks: [String]
    public var mounts: [ContainerMount]

    public init(id: String, name: String, image: String, state: ContainerState, status: String, created: Date, ports: [PortBinding] = [],
                labels: [String: String] = [:], composeProject: String? = nil, composeService: String? = nil, health: ContainerHealth = .none,
                restarts: Int = 0, networks: [String] = [], mounts: [ContainerMount] = []) {
        self.id = id
        self.name = name
        self.image = image
        self.state = state
        self.status = status
        self.created = created
        self.ports = ports
        self.labels = labels
        self.composeProject = composeProject
        self.composeService = composeService
        self.health = health
        self.restarts = restarts
        self.networks = networks
        self.mounts = mounts
    }

    /// The first 12 characters of the id.
    public var shortID: String { String(id.prefix(12)) }
}

/// What `inspect` adds to a container.
public struct ContainerDetails: Equatable, Hashable, Codable, Sendable {
    public var container: Container
    public var command: [String]
    public var entrypoint: [String]
    public var env: [String]
    public var workingDir: String
    public var ipAddress: String?
    public var startedAt: Date?
    public var finishedAt: Date?
    public var exitCode: Int?
    public var restartPolicy: String

    public init(container: Container, command: [String] = [], entrypoint: [String] = [], env: [String] = [], workingDir: String = "/",
                ipAddress: String? = nil, startedAt: Date? = nil, finishedAt: Date? = nil, exitCode: Int? = nil, restartPolicy: String = "no") {
        self.container = container
        self.command = command
        self.entrypoint = entrypoint
        self.env = env
        self.workingDir = workingDir
        self.ipAddress = ipAddress
        self.startedAt = startedAt
        self.finishedAt = finishedAt
        self.exitCode = exitCode
        self.restartPolicy = restartPolicy
    }
}

/// A Compose project: the containers that share a `com.docker.compose.project` label.
public struct ComposeProject: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var name: String
    public var containers: [Container]
    /// `com.docker.compose.project.working_dir`, when present.
    public var workingDir: String?

    public var id: String { name }

    public init(name: String, containers: [Container], workingDir: String? = nil) {
        self.name = name
        self.containers = containers
        self.workingDir = workingDir
    }

    public var runningCount: Int { containers.filter { $0.state.isRunning }.count }

    /// Groups containers into Compose projects (sorted by name) and the loose containers (in the given order).
    public static func group(_ containers: [Container]) -> (projects: [ComposeProject], loose: [Container]) {
        var byProject: [String: [Container]] = [:]
        var loose: [Container] = []
        for container in containers {
            if let project = container.composeProject { byProject[project, default: []].append(container) } else { loose.append(container) }
        }
        let projects = byProject.keys.sorted().map { name in
            let members = byProject[name] ?? []
            return ComposeProject(name: name, containers: members, workingDir: members.first?.labels["com.docker.compose.project.working_dir"])
        }
        return (projects, loose)
    }
}

/// An action on a container.
public enum ContainerAction: String, Codable, Sendable, CaseIterable {
    case start, stop, restart, kill, pause, unpause
}

/// One sample of a container's resource use.
extension ContainerStats {
    /// The sum of the samples: one row for a whole machine (`containerID` is `total`). The one copy of the totals code (CLI and engine).
    public static func total(of samples: [ContainerStats]) -> ContainerStats {
        ContainerStats(
            containerID: "total", time: samples.map(\.time).max() ?? Date(), cpuPercent: (samples.reduce(0) { $0 + $1.cpuPercent } * 100).rounded() / 100,
            memoryBytes: samples.reduce(0) { $0 + $1.memoryBytes }, memoryLimitBytes: samples.reduce(0) { $0 + $1.memoryLimitBytes },
            networkRxBytes: samples.reduce(0) { $0 + $1.networkRxBytes }, networkTxBytes: samples.reduce(0) { $0 + $1.networkTxBytes },
            blockReadBytes: samples.reduce(0) { $0 + $1.blockReadBytes }, blockWriteBytes: samples.reduce(0) { $0 + $1.blockWriteBytes },
            pids: samples.reduce(0) { $0 + $1.pids }
        )
    }
}

public struct ContainerStats: Equatable, Hashable, Codable, Sendable {
    public var containerID: String
    public var time: Date
    /// CPU in percent of one CPU (can exceed 100 on several CPUs).
    public var cpuPercent: Double
    public var memoryBytes: Int64
    public var memoryLimitBytes: Int64
    public var networkRxBytes: Int64
    public var networkTxBytes: Int64
    public var blockReadBytes: Int64
    public var blockWriteBytes: Int64
    public var pids: Int

    public init(containerID: String, time: Date, cpuPercent: Double = 0, memoryBytes: Int64 = 0, memoryLimitBytes: Int64 = 0, networkRxBytes: Int64 = 0,
                networkTxBytes: Int64 = 0, blockReadBytes: Int64 = 0, blockWriteBytes: Int64 = 0, pids: Int = 0) {
        self.containerID = containerID
        self.time = time
        self.cpuPercent = cpuPercent
        self.memoryBytes = memoryBytes
        self.memoryLimitBytes = memoryLimitBytes
        self.networkRxBytes = networkRxBytes
        self.networkTxBytes = networkTxBytes
        self.blockReadBytes = blockReadBytes
        self.blockWriteBytes = blockWriteBytes
        self.pids = pids
    }
}

/// One log line of a container or pod.
public struct LogLine: Equatable, Hashable, Codable, Sendable {
    public enum Stream: String, Codable, Sendable { case stdout, stderr }
    public var stream: Stream
    public var time: Date?
    public var text: String

    public init(stream: Stream = .stdout, time: Date? = nil, text: String) {
        self.stream = stream
        self.time = time
        self.text = text
    }
}

/// What part of a log to stream.
public struct LogOptions: Equatable, Hashable, Codable, Sendable {
    /// Lines from the end to start with; nil for all.
    public var tail: Int?
    /// Keep streaming new lines.
    public var follow: Bool
    public var since: Date?
    public var timestamps: Bool

    public init(tail: Int? = 500, follow: Bool = true, since: Date? = nil, timestamps: Bool = true) {
        self.tail = tail
        self.follow = follow
        self.since = since
        self.timestamps = timestamps
    }
}

/// An event of the Docker event stream (containers only matter to the UI).
public struct ContainerEvent: Equatable, Hashable, Codable, Sendable {
    /// `container`, `image`, `volume` or `network`.
    public var type: String
    /// e.g. `start`, `die`, `destroy`, `create`, `health_status`.
    public var action: String
    /// The object's id or name.
    public var id: String
    public var time: Date

    public init(type: String = "container", action: String, id: String, time: Date) {
        self.type = type
        self.action = action
        self.id = id
        self.time = time
    }
}

/// One entry of a folder inside a container (Files tab).
public struct FileEntry: Identifiable, Equatable, Hashable, Codable, Sendable {
    public enum Kind: String, Codable, Sendable { case file, directory, symlink, other }
    /// Full path inside the container.
    public var path: String
    public var name: String
    public var kind: Kind
    public var size: Int64
    public var modified: Date?
    /// e.g. `-rw-r--r--`.
    public var mode: String
    public var linkTarget: String?

    public var id: String { path }

    public init(path: String, name: String, kind: Kind, size: Int64 = 0, modified: Date? = nil, mode: String = "", linkTarget: String? = nil) {
        self.path = path
        self.name = name
        self.kind = kind
        self.size = size
        self.modified = modified
        self.mode = mode
        self.linkTarget = linkTarget
    }
}

/// The direct children of a folder inside a container.
public struct FileListing: Equatable, Hashable, Codable, Sendable {
    public var entries: [FileEntry]
    /// The scan stopped early (too many entries below the folder, or too slow): the list may miss entries.
    public var truncated: Bool

    public init(entries: [FileEntry], truncated: Bool = false) {
        self.entries = entries
        self.truncated = truncated
    }
}

/// Terminal grid size.
public struct TerminalSize: Equatable, Hashable, Codable, Sendable {
    public var columns: Int
    public var rows: Int

    public init(columns: Int = 80, rows: Int = 24) {
        self.columns = columns
        self.rows = rows
    }
}
