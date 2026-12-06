import ComposableArchitecture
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

    /// What a one-click create costs before the press (T10, EV2-01): the one-click create is offered only with no machine, so it is always the
    /// first create (the Linux image is not cached yet), the same estimate as the New Machine sheet's first machine.
    public static let estimate = "about 300 MB to download, 1 to 5 minutes"

    /// The two lines under Create Default Machine (D-039, §6, T10): sizes as limits and the engine on the first, the download and the time on
    /// the second: "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit)\nabout 300 MB to download, 1 to 5 minutes".
    /// No engine part while the capability is not checked.
    public static func caption(hostMemoryBytes: UInt64, engine: EngineCapability = .notChecked, vmType: VMType? = nil) -> String {
        let config = MachineConfig.recommended(hostMemoryBytes: hostMemoryBytes, engine: engine)
        let type = vmType ?? config.vmType
        let engineWords = engine.missing == .notChecked ? "" : " · \(EngineWords.caption(type))"
        return "\(config.cpus) CPUs · \(Int(config.memoryGiB)) GB memory limit · \(config.diskGiB) GB disk limit\(engineWords)\n\(estimate)"
    }

    /// Creates the recommended default machine on the engine this Mac offers (`EngineClient`, D-039). Used only when no machine exists, so it
    /// always becomes docker's target (D-037).
    public static func create(machines: MachinesClient, host: HostClient) async throws {
        @Dependency(\.engineClient) var engines
        let engine = await engines.capability(false)
        // The engine chosen on the page ("Use Apple Virtualization instead"), else the Mac's default: the same as the Machines page's create.
        @Shared(.engineChoice) var choice
        let state = DefaultEngineFeature.State(capability: engine, chosen: choice)
        // Krunkit chosen but missing: the pages keep Create off with the reason; a caller without that check gets the Mac's working engine.
        let config = state.blocked ? MachineConfig.recommended(hostMemoryBytes: host.memoryBytes(), activate: true, engine: engine)
            : state.config(hostMemoryBytes: host.memoryBytes(), activate: true)
        try await machines.create(config)
    }
}

/// Creates the recommended default machine (`DefaultMachine.create`).
public func createDefaultMachine(machines: MachinesClient, host: HostClient) async throws {
    try await DefaultMachine.create(machines: machines, host: host)
}
