import Foundation

/// The state of a Colima machine (a Colima profile).
public enum MachineStatus: String, Codable, Sendable, CaseIterable {
    case running, stopped, starting, stopping, error

    public var isBusy: Bool { self == .starting || self == .stopping }
}

/// The container runtime of a machine (`colima start --runtime`).
public enum ContainerRuntime: String, Codable, Sendable, CaseIterable {
    case docker, containerd, incus
}

/// The virtual machine type (`--vm-type`).
public enum VMType: String, Codable, Sendable, CaseIterable {
    case vz, qemu, krunkit
}

/// How host folders are shared (`--mount-type`).
public enum MountType: String, Codable, Sendable, CaseIterable {
    case virtiofs, sshfs
    case ninep = "9p"
}

/// The guest architecture (`--arch`).
public enum MachineArch: String, Codable, Sendable, CaseIterable {
    case aarch64, x86_64
    /// The host's architecture (Colima's default).
    case host
}

/// The port forwarder (`--port-forwarder`).
public enum PortForwarder: String, Codable, Sendable, CaseIterable {
    case ssh, grpc, none
}

/// One Colima machine (profile) as the list and detail pages show it.
public struct Machine: Identifiable, Equatable, Hashable, Codable, Sendable {
    /// Profile name, e.g. `default`.
    public var name: String
    public var status: MachineStatus
    /// Guest architecture as Colima reports it, e.g. `aarch64`.
    public var arch: String
    public var cpus: Int
    public var memoryBytes: Int64
    public var diskBytes: Int64
    public var runtime: ContainerRuntime
    public var vmType: VMType
    public var mountType: MountType
    /// Kubernetes is enabled on the machine.
    public var kubernetes: Bool
    /// Path of the Docker socket (no `unix://`), when the runtime is Docker and the machine runs.
    public var dockerSocket: String?
    /// The machine's reachable IP address, when configured.
    public var address: String?

    public var id: String { name }

    public init(name: String, status: MachineStatus, arch: String = "aarch64", cpus: Int = 2, memoryBytes: Int64 = 2 << 30, diskBytes: Int64 = 100 << 30,
                runtime: ContainerRuntime = .docker, vmType: VMType = .vz, mountType: MountType = .virtiofs, kubernetes: Bool = false,
                dockerSocket: String? = nil, address: String? = nil) {
        self.name = name
        self.status = status
        self.arch = arch
        self.cpus = cpus
        self.memoryBytes = memoryBytes
        self.diskBytes = diskBytes
        self.runtime = runtime
        self.vmType = vmType
        self.mountType = mountType
        self.kubernetes = kubernetes
        self.dockerSocket = dockerSocket
        self.address = address
    }
}

/// A host folder shared into the machine (`--mount <path>[:w]`).
public struct MachineMount: Equatable, Hashable, Codable, Sendable {
    public var location: String
    public var writable: Bool

    public init(location: String, writable: Bool = false) {
        self.location = location
        self.writable = writable
    }
}

/// Every create and edit field of `colima start` (Colima 0.10.3). Create passes all of them as flags; edit passes the changed ones.
public struct MachineConfig: Equatable, Hashable, Codable, Sendable {
    /// Profile name (`--profile`).
    public var name: String
    public var cpus: Int
    /// Memory in GiB (`--memory`).
    public var memoryGiB: Double
    /// Disk in GiB (`--disk`).
    public var diskGiB: Int
    /// Root disk in GiB (`--root-disk`).
    public var rootDiskGiB: Int
    public var vmType: VMType
    public var runtime: ContainerRuntime
    public var arch: MachineArch
    public var kubernetes: Bool
    /// `--kubernetes-version`, e.g. `v1.33.4+k3s1`; nil for Colima's default.
    public var kubernetesVersion: String?
    /// `--vz-rosetta`.
    public var vzRosetta: Bool
    public var mounts: [MachineMount]
    public var mountType: MountType
    /// `--network-address`: give the machine a reachable IP address.
    public var networkAddress: Bool
    /// `--dns` servers.
    public var dns: [String]
    /// `--env KEY=VALUE` for the VM.
    public var env: [String: String]
    /// `--hostname`; nil for Colima's default.
    public var hostname: String?
    /// `--ssh-agent`: forward the host's SSH agent.
    public var sshAgent: Bool
    public var portForwarder: PortForwarder
    /// `--activate`: make this machine the current Docker context (false unless asked).
    public var activate: Bool

    public init(name: String = "default", cpus: Int = 2, memoryGiB: Double = 2, diskGiB: Int = 100, rootDiskGiB: Int = 20, vmType: VMType = .vz,
                runtime: ContainerRuntime = .docker, arch: MachineArch = .host, kubernetes: Bool = false, kubernetesVersion: String? = nil,
                vzRosetta: Bool = false, mounts: [MachineMount] = [], mountType: MountType = .virtiofs, networkAddress: Bool = false,
                dns: [String] = [], env: [String: String] = [:], hostname: String? = nil, sshAgent: Bool = false,
                portForwarder: PortForwarder = .ssh, activate: Bool = false) {
        self.name = name
        self.cpus = cpus
        self.memoryGiB = memoryGiB
        self.diskGiB = diskGiB
        self.rootDiskGiB = rootDiskGiB
        self.vmType = vmType
        self.runtime = runtime
        self.arch = arch
        self.kubernetes = kubernetes
        self.kubernetesVersion = kubernetesVersion
        self.vzRosetta = vzRosetta
        self.mounts = mounts
        self.mountType = mountType
        self.networkAddress = networkAddress
        self.dns = dns
        self.env = env
        self.hostname = hostname
        self.sshAgent = sshAgent
        self.portForwarder = portForwarder
        self.activate = activate
    }
}

/// Live resource use inside a running machine (an ssh probe).
public struct VMUsage: Equatable, Hashable, Codable, Sendable {
    /// CPU use in percent of all the machine's CPUs (0...100).
    public var cpuPercent: Double
    public var memoryUsedBytes: Int64
    public var memoryTotalBytes: Int64
    public var diskUsedBytes: Int64
    public var diskTotalBytes: Int64
    public var uptimeSeconds: Int

    public init(cpuPercent: Double = 0, memoryUsedBytes: Int64 = 0, memoryTotalBytes: Int64 = 0, diskUsedBytes: Int64 = 0, diskTotalBytes: Int64 = 0, uptimeSeconds: Int = 0) {
        self.cpuPercent = cpuPercent
        self.memoryUsedBytes = memoryUsedBytes
        self.memoryTotalBytes = memoryTotalBytes
        self.diskUsedBytes = diskUsedBytes
        self.diskTotalBytes = diskTotalBytes
        self.uptimeSeconds = uptimeSeconds
    }
}

/// Facts about a machine's Docker engine (`/version` and `/info`).
public struct EngineInfo: Equatable, Hashable, Codable, Sendable {
    public var version: String
    public var apiVersion: String
    public var os: String
    public var kernel: String
    public var containers: Int
    public var running: Int
    public var images: Int

    public init(version: String, apiVersion: String, os: String, kernel: String, containers: Int = 0, running: Int = 0, images: Int = 0) {
        self.version = version
        self.apiVersion = apiVersion
        self.os = os
        self.kernel = kernel
        self.containers = containers
        self.running = running
        self.images = images
    }
}

/// Disk use of an engine (`/system/df`).
public struct DiskUsage: Equatable, Hashable, Codable, Sendable {
    public var imagesBytes: Int64
    public var containersBytes: Int64
    public var volumesBytes: Int64
    public var buildCacheBytes: Int64
    /// Bytes a prune would give back.
    public var reclaimableBytes: Int64

    public init(imagesBytes: Int64 = 0, containersBytes: Int64 = 0, volumesBytes: Int64 = 0, buildCacheBytes: Int64 = 0, reclaimableBytes: Int64 = 0) {
        self.imagesBytes = imagesBytes
        self.containersBytes = containersBytes
        self.volumesBytes = volumesBytes
        self.buildCacheBytes = buildCacheBytes
        self.reclaimableBytes = reclaimableBytes
    }

    public var totalBytes: Int64 { imagesBytes + containersBytes + volumesBytes + buildCacheBytes }
}

/// The host's resources (limits for the machine sheet).
public struct HostResources: Equatable, Hashable, Codable, Sendable {
    public var cpuCount: Int
    public var memoryBytes: Int64
    public var diskFreeBytes: Int64

    public init(cpuCount: Int, memoryBytes: Int64, diskFreeBytes: Int64) {
        self.cpuCount = cpuCount
        self.memoryBytes = memoryBytes
        self.diskFreeBytes = diskFreeBytes
    }
}

extension MachineConfig {
    /// The recommended settings of a one-click machine: Colima's defaults (2 CPUs, 100 GB disk, Docker; virtiofs on vz, sshfs on krunkit) with 4 GB memory on a Mac
    /// with 16 GB or more, else 2 GB (`DefaultMachine.memoryGiB`). The engine follows the capability (D-039): Krunkit on an eligible Mac
    /// (no Rosetta: Krunkit has none), else Apple Virtualization with Rosetta when the Mac has it.
    public static func recommended(name: String = DefaultMachine.name, hostMemoryBytes: UInt64, activate: Bool = true,
                                   engine: EngineCapability = .notChecked) -> MachineConfig {
        recommended(name: name, hostMemoryBytes: hostMemoryBytes, activate: activate, vmType: engine.defaultVMType, engine: engine)
    }

    /// The recommended settings on a chosen engine ("Use Apple Virtualization instead" passes `.vz`).
    public static func recommended(name: String = DefaultMachine.name, hostMemoryBytes: UInt64, activate: Bool = true, vmType: VMType,
                                   engine: EngineCapability) -> MachineConfig {
        var config = MachineConfig(name: name, cpus: 2, memoryGiB: DefaultMachine.memoryGiB(hostMemoryBytes: hostMemoryBytes), diskGiB: 100, vmType: .vz,
                                   runtime: .docker, mountType: .virtiofs, activate: activate)
        config.setEngine(vmType, rosetta: engine.rosetta)
        return config
    }

    /// Switches a new machine's engine and the fields that go with it: vz gets virtiofs; krunkit gets sshfs (Colima 0.10.3 passes 9p to Lima
    /// for any engine but vz, and Lima's krunkit driver refuses 9p: only `--mount-type sshfs` starts, seen on the real tools); qemu keeps a
    /// non-virtiofs type. Rosetta only with vz.
    public mutating func setEngine(_ type: VMType, rosetta: Bool) {
        vmType = type
        switch type {
        case .vz: mountType = .virtiofs
        case .krunkit: mountType = .sshfs
        case .qemu: if mountType == .virtiofs { mountType = .sshfs }
        }
        vzRosetta = type == .vz && rosetta && arch != .x86_64
    }
}
