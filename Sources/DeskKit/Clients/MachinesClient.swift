import Dependencies
import DependenciesMacros
import Foundation

/// Colima machines: list, details, lifecycle, create and edit by `colima start` flags, usage, version.
/// `liveValue` is set by the app root from DeskBackend (`MachinesClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct MachinesClient: Sendable {
    /// Every machine (`colima list`). Throws `colimaNotInstalled` when there is no colima.
    public var list: @Sendable () async throws -> [Machine]
    /// One machine with its current status (`colima status`).
    public var details: @Sendable (_ name: String) async throws -> Machine
    /// The machine's configuration, for the edit sheet.
    public var config: @Sendable (_ name: String) async throws -> MachineConfig
    /// Starts a stopped machine; returns when it runs. Progress goes to OperationsClient.
    public var start: @Sendable (_ name: String) async throws -> Void
    public var stop: @Sendable (_ name: String) async throws -> Void
    /// Stops a machine that does not stop (`colima stop --force`).
    public var forceStop: @Sendable (_ name: String) async throws -> Void
    public var restart: @Sendable (_ name: String) async throws -> Void
    /// Creates and starts a machine with every field of the config as a flag.
    public var create: @Sendable (_ config: MachineConfig) async throws -> Void
    /// Applies a changed config (Colima restarts the machine with the new flags).
    public var edit: @Sendable (_ config: MachineConfig) async throws -> Void
    /// Deletes a machine; `withData` also deletes its container data disk.
    public var delete: @Sendable (_ name: String, _ withData: Bool) async throws -> Void
    /// Live resource use of a running machine.
    public var usage: @Sendable (_ name: String) async throws -> VMUsage
    /// The Colima version, e.g. `0.10.3`.
    public var version: @Sendable () async throws -> String
    /// The machine's Docker engine facts.
    public var engineInfo: @Sendable (_ name: String) async throws -> EngineInfo
    /// The machine's Docker disk use.
    public var diskUsage: @Sendable (_ name: String) async throws -> DiskUsage
    /// The machine's log files, read only (Colima, Lima, boot console): the last lines of each.
    public var logs: @Sendable (_ name: String) async throws -> [MachineLog]
    /// One reading of the machine's process on the Mac (Lima's host agent, pid in `ha.pid`): CPU time and memory, for the Stats tab.
    public var process: @Sendable (_ name: String) async throws -> MachineProcessSample
}

extension MachinesClient: TestDependencyKey {
    public static let testValue = MachinesClient()
    public static var previewValue: MachinesClient { PreviewWorld.value(MachinesClient.self) ?? MachinesClient() }
}

extension DependencyValues {
    public var machinesClient: MachinesClient {
        get { self[MachinesClient.self] }
        set { self[MachinesClient.self] = newValue }
    }
}
