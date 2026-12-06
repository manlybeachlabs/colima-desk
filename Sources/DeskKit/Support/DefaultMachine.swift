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

    /// The line under Create Default Machine: "2 CPUs · 4 GB memory · 100 GB disk · about 300 MB to download, 1 to 5 minutes".
    public static func caption(hostMemoryBytes: UInt64) -> String {
        let config = MachineConfig.recommended(hostMemoryBytes: hostMemoryBytes)
        return "\(config.cpus) CPUs · \(Int(config.memoryGiB)) GB memory · \(config.diskGiB) GB disk · about 300 MB to download, 1 to 5 minutes"
    }

    /// Creates the recommended default machine. Used only when no machine exists, so it always becomes docker's target (D-037).
    public static func create(machines: MachinesClient, host: HostClient) async throws {
        try await machines.create(.recommended(hostMemoryBytes: host.memoryBytes(), activate: true))
    }
}

/// Creates the recommended default machine (`DefaultMachine.create`).
public func createDefaultMachine(machines: MachinesClient, host: HostClient) async throws {
    try await DefaultMachine.create(machines: machines, host: host)
}
