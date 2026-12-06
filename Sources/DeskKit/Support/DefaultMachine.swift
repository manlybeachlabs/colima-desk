import Dependencies
import Foundation

/// The one-click default machine (D-037): Colima's defaults with memory by the Mac's size, activated for docker commands.
public enum DefaultMachine {
    /// The default machine's name.
    public static let name = "default"
    /// A Mac with at least this much memory gets `largeMemoryGiB`, else `smallMemoryGiB`.
    public static let largeMacBytes: UInt64 = 16 << 30
    public static let largeMemoryGiB: Double = 4
    public static let smallMemoryGiB: Double = 2

    /// The memory for a Mac of this size.
    public static func memoryGiB(hostMemoryBytes: UInt64) -> Double {
        hostMemoryBytes >= largeMacBytes ? largeMemoryGiB : smallMemoryGiB
    }

    /// The line under Create Default Machine, sizes as limits and the engine (D-039, §6):
    /// "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit) · about 300 MB to download".
    /// No engine part while the capability is not checked.
    public static func caption(hostMemoryBytes: UInt64, engine: EngineCapability = .notChecked, vmType: VMType? = nil) -> String {
        let config = MachineConfig.recommended(hostMemoryBytes: hostMemoryBytes, engine: engine)
        let type = vmType ?? config.vmType
        let engineWords = engine.missing == .notChecked ? "" : " · \(EngineWords.caption(type))"
        return "\(config.cpus) CPUs · \(Int(config.memoryGiB)) GB memory limit · \(config.diskGiB) GB disk limit\(engineWords) · about 300 MB to download"
    }

    /// Creates the recommended default machine on the engine this Mac offers (`EngineClient`, D-039). Used only when no machine exists, so it
    /// always becomes docker's target (D-037).
    public static func create(machines: MachinesClient, host: HostClient) async throws {
        @Dependency(\.engineClient) var engines
        let engine = await engines.capability(false)
        try await machines.create(.recommended(hostMemoryBytes: host.memoryBytes(), activate: true, engine: engine))
    }
}

/// Creates the recommended default machine (`DefaultMachine.create`).
public func createDefaultMachine(machines: MachinesClient, host: HostClient) async throws {
    try await DefaultMachine.create(machines: machines, host: host)
}
