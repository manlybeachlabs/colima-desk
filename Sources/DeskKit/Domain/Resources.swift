import Foundation

/// A Docker image. (Named ContainerImage, not Image, so it never clashes with SwiftUI.Image.)
public struct ContainerImage: Identifiable, Equatable, Hashable, Codable, Sendable {
    /// `sha256:...`
    public var id: String
    /// `repo:tag` references; empty for a dangling image.
    public var tags: [String]
    public var sizeBytes: Int64
    public var created: Date
    /// Containers that use the image.
    public var containers: Int
    public var architecture: String

    public init(id: String, tags: [String], sizeBytes: Int64, created: Date, containers: Int = 0, architecture: String = "") {
        self.id = id
        self.tags = tags
        self.sizeBytes = sizeBytes
        self.created = created
        self.containers = containers
        self.architecture = architecture
    }

    public var isDangling: Bool { tags.isEmpty }
    public var shortID: String { String(id.replacingOccurrences(of: "sha256:", with: "").prefix(12)) }
}

/// One progress message of an image pull.
public struct PullProgress: Equatable, Hashable, Codable, Sendable {
    /// Layer id, nil for overall messages.
    public var layer: String?
    /// e.g. `Downloading`, `Pull complete`, `Status: Downloaded newer image for nginx:latest`.
    public var status: String
    public var currentBytes: Int64?
    public var totalBytes: Int64?

    public init(layer: String? = nil, status: String, currentBytes: Int64? = nil, totalBytes: Int64? = nil) {
        self.layer = layer
        self.status = status
        self.currentBytes = currentBytes
        self.totalBytes = totalBytes
    }
}

/// What a prune gave back.
public struct PruneResult: Equatable, Hashable, Codable, Sendable {
    public var deleted: [String]
    public var reclaimedBytes: Int64

    public init(deleted: [String] = [], reclaimedBytes: Int64 = 0) {
        self.deleted = deleted
        self.reclaimedBytes = reclaimedBytes
    }
}

/// A Docker volume.
public struct Volume: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var name: String
    public var driver: String
    public var mountpoint: String
    public var created: Date
    /// Bytes used; nil when unknown.
    public var sizeBytes: Int64?
    /// Containers that mount it.
    public var usedBy: [String]
    public var labels: [String: String]

    public var id: String { name }

    public init(name: String, driver: String = "local", mountpoint: String = "", created: Date, sizeBytes: Int64? = nil, usedBy: [String] = [], labels: [String: String] = [:]) {
        self.name = name
        self.driver = driver
        self.mountpoint = mountpoint.isEmpty ? "/var/lib/docker/volumes/\(name)/_data" : mountpoint
        self.created = created
        self.sizeBytes = sizeBytes
        self.usedBy = usedBy
        self.labels = labels
    }

    public var composeProject: String? { labels["com.docker.compose.project"] }
}

/// A Docker network.
public struct Network: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var id: String
    public var name: String
    /// `bridge`, `host`, `null`, `overlay`, ...
    public var driver: String
    /// `local` or `swarm`.
    public var scope: String
    public var subnet: String?
    public var gateway: String?
    public var `internal`: Bool
    /// Names of the attached containers.
    public var containers: [String]
    public var created: Date
    public var labels: [String: String]

    public init(id: String, name: String, driver: String = "bridge", scope: String = "local", subnet: String? = nil, gateway: String? = nil,
                internal: Bool = false, containers: [String] = [], created: Date, labels: [String: String] = [:]) {
        self.id = id
        self.name = name
        self.driver = driver
        self.scope = scope
        self.subnet = subnet
        self.gateway = gateway
        self.internal = `internal`
        self.containers = containers
        self.created = created
        self.labels = labels
    }

    /// `bridge`, `host` and `none` come with Docker and cannot be removed.
    public var isBuiltIn: Bool { ["bridge", "host", "none"].contains(name) }
}

/// A Docker or Kubernetes context.
public struct DeskContext: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var name: String
    /// Docker endpoint (`unix:///...`) or Kubernetes cluster server.
    public var endpoint: String
    public var isCurrent: Bool

    public var id: String { name }

    public init(name: String, endpoint: String, isCurrent: Bool = false) {
        self.name = name
        self.endpoint = endpoint
        self.isCurrent = isCurrent
    }
}

/// Docker's rule for a volume name, shared by the New Volume sheet and `cdesk volumes create`: a letter or digit first, then letters,
/// digits, dot, dash or underscore; at least two characters.
public enum VolumeName {
    public static func problem(for name: String, existing: Set<String> = []) -> String? {
        if name.isEmpty { return nil }
        if existing.contains(name) { return "A volume named \(name) already exists" }
        if name.count < 2 { return "Use at least two characters" }
        if let first = name.first, !(first.isASCII && (first.isLetter || first.isNumber)) { return "Start with a letter or a digit" }
        if name.contains(where: { !($0.isASCII && ($0.isLetter || $0.isNumber)) && !"._-".contains($0) }) {
            return "Use letters, digits, dot, dash and underscore only"
        }
        return nil
    }
}
