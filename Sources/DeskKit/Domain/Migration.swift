import Foundation

/// File > Migrate from Docker Desktop… (D-042, parity C17): what Docker Desktop has, what the Colima machine has, and the plan between them.
/// Nothing in Docker Desktop is changed or deleted: it is only read (its volumes through a short-lived helper container that is removed after).
public enum DockerDesktop {
    /// The Docker context Docker Desktop writes on a Mac.
    public static let contextName = "desktop-linux"

    /// Where Docker Desktop stands, from its Docker context and its socket.
    public enum Status: Equatable, Sendable {
        /// No `desktop-linux` context: Docker Desktop was never installed (or its context was removed).
        case notInstalled
        /// The context exists but its socket does not answer: Docker Desktop is not running.
        case notRunning(socket: String)
        /// The context's socket answers.
        case running(socket: String)

        public var socket: String? {
            switch self {
            case .notInstalled: nil
            case .notRunning(let socket), .running(let socket): socket
            }
        }
    }

    /// The socket path of a context endpoint (`unix:///Users/me/.docker/run/docker.sock`); nil for anything not a unix socket.
    public static func socketPath(endpoint: String) -> String? {
        guard endpoint.hasPrefix("unix://") else { return nil }
        let path = String(endpoint.dropFirst("unix://".count))
        return path.isEmpty ? nil : path
    }

    /// Docker Desktop's context among the Docker contexts, if any.
    public static func context(in contexts: [DeskContext]) -> DeskContext? {
        contexts.first { $0.name == contextName }
    }
}

/// One image of Docker Desktop: all its tags travel together (one `docker save` of the image).
public struct MigrationImage: Equatable, Hashable, Sendable, Identifiable {
    public var id: String
    public var tags: [String]
    public var size: Int64
    public init(id: String, tags: [String], size: Int64) {
        self.id = id
        self.tags = tags
        self.size = size
    }
    /// The name shown and used for the copy: the first tag, else the short id.
    public var name: String { tags.first ?? String(id.replacingOccurrences(of: "sha256:", with: "").prefix(12)) }
}

/// One volume of Docker Desktop with its labels (Compose's stay, so the volume belongs to its project on Colima too).
public struct MigrationVolume: Equatable, Hashable, Sendable, Identifiable {
    public var name: String
    public var size: Int64
    public var labels: [String: String]
    public var id: String { name }
    public init(name: String, size: Int64, labels: [String: String] = [:]) {
        self.name = name
        self.size = size
        self.labels = labels
    }
}

/// One container of Docker Desktop: re-created (stopped) on Colima from its settings.
public struct MigrationContainer: Equatable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var image: String
    /// Its Compose project (`com.docker.compose.project`), so the group shows on Colima too.
    public var project: String?
    /// Host folders it mounts (kept as paths; a warning says they must exist on the Mac and be shared with the machine).
    public var bindPaths: [String]
    /// Volumes it mounts by name.
    public var volumes: [String]
    /// Its user networks (not bridge, host or none): made on Colima first when missing.
    public var networks: [String]
    public init(id: String, name: String, image: String, project: String? = nil, bindPaths: [String] = [], volumes: [String] = [], networks: [String] = []) {
        self.id = id
        self.name = name
        self.image = image
        self.project = project
        self.bindPaths = bindPaths
        self.volumes = volumes
        self.networks = networks
    }
}

/// What Docker Desktop has.
public struct MigrationInventory: Equatable, Sendable {
    public var images: [MigrationImage]
    public var volumes: [MigrationVolume]
    public var containers: [MigrationContainer]
    public init(images: [MigrationImage] = [], volumes: [MigrationVolume] = [], containers: [MigrationContainer] = []) {
        self.images = images
        self.volumes = volumes
        self.containers = containers
    }
    public var isEmpty: Bool { images.isEmpty && volumes.isEmpty && containers.isEmpty }
}

/// The names the Colima machine has already: an item whose name is taken is skipped and listed.
public struct MigrationTargetNames: Equatable, Sendable {
    public var imageTags: Set<String>
    public var volumes: Set<String>
    public var containers: Set<String>
    public init(imageTags: Set<String> = [], volumes: Set<String> = [], containers: Set<String> = []) {
        self.imageTags = imageTags
        self.volumes = volumes
        self.containers = containers
    }
}

/// The three kinds the sheet offers, in the order they are copied (a container needs its image and its volumes first).
public enum MigrationKind: String, CaseIterable, Equatable, Hashable, Sendable, Codable {
    case images, volumes, containers
}

/// One thing to copy (or skipped, with the reason).
public struct MigrationItem: Equatable, Hashable, Sendable, Identifiable {
    public enum Source: Equatable, Hashable, Sendable {
        case image(MigrationImage)
        case volume(MigrationVolume)
        case container(MigrationContainer)
    }
    public var source: Source
    public var kind: MigrationKind {
        switch source {
        case .image: .images
        case .volume: .volumes
        case .container: .containers
        }
    }
    public var name: String {
        switch source {
        case .image(let image): image.name
        case .volume(let volume): volume.name
        case .container(let container): container.name
        }
    }
    public var size: Int64 {
        switch source {
        case .image(let image): image.size
        case .volume(let volume): volume.size
        case .container: 0
        }
    }
    public var id: String { "\(kind.rawValue)/\(name)" }
    public init(_ source: Source) { self.source = source }
}

/// What a press of Copy does: the items in copy order, the ones skipped because the name is taken, and the warnings.
public struct MigrationPlan: Equatable, Sendable {
    public var items: [MigrationItem]
    public var skipped: [MigrationItem]
    /// Plain sentences ("web mounts /Users/me/site from your Mac: …").
    public var warnings: [String]

    public init(items: [MigrationItem] = [], skipped: [MigrationItem] = [], warnings: [String] = []) {
        self.items = items
        self.skipped = skipped
        self.warnings = warnings
    }

    /// The plan for the kinds chosen. Images: skipped when every tag is on the machine already; volumes and containers: when the name is.
    /// Images by size (largest last, so the counts move early), volumes and containers by name; Compose containers stay together.
    public static func make(_ inventory: MigrationInventory, target: MigrationTargetNames, kinds: Set<MigrationKind>) -> MigrationPlan {
        var plan = MigrationPlan()
        if kinds.contains(.images) {
            for image in inventory.images.sorted(by: { ($0.size, $0.name) < ($1.size, $1.name) }) {
                let item = MigrationItem(.image(image))
                if !image.tags.isEmpty, image.tags.allSatisfy(target.imageTags.contains) { plan.skipped.append(item) } else { plan.items.append(item) }
            }
        }
        if kinds.contains(.volumes) {
            for volume in inventory.volumes.sorted(by: { $0.name < $1.name }) {
                let item = MigrationItem(.volume(volume))
                if target.volumes.contains(volume.name) { plan.skipped.append(item) } else { plan.items.append(item) }
            }
        }
        if kinds.contains(.containers) {
            let ordered = inventory.containers.sorted { ($0.project ?? "~", $0.name) < ($1.project ?? "~", $1.name) }
            for container in ordered {
                let item = MigrationItem(.container(container))
                if target.containers.contains(container.name) { plan.skipped.append(item); continue }
                plan.items.append(item)
                for path in container.bindPaths {
                    plan.warnings.append("\(container.name) uses the folder \(path) of your Mac. It works on Colima only when that folder is shared with the machine.")
                }
            }
        }
        return plan
    }

    public func count(_ kind: MigrationKind) -> Int { items.filter { $0.kind == kind }.count }
    public func bytes(_ kind: MigrationKind) -> Int64 { items.filter { $0.kind == kind }.reduce(0) { $0 + $1.size } }
    public var totalBytes: Int64 { items.reduce(0) { $0 + $1.size } }
}

/// The progress of one item's copy: bytes moved so far (images and volumes), and the end.
public enum MigrationProgress: Equatable, Sendable {
    case bytes(Int64)
}
