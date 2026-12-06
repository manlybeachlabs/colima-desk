import ArgumentParser
import DeskKit
import Foundation

/// The `--machine` option of images, volumes and networks: without it, the machine docker commands use when it runs, else the first
/// running machine (spec S16, M26).
@available(macOS 26, *)
public struct ResourceMachineOption: ParsableArguments, @unchecked Sendable {
    @Option(name: [.short, .customLong("machine")], help: "Machine name (default: the machine docker commands use; see cdesk context show).")
    public var machine: String?
    public init() {}

    /// The machine to work on: the named one, else the running machine docker commands use, else the first running one.
    public func resolve() async throws -> String {
        if let machine { return machine }
        let clients = CLIRuntime.make()
        let machines = try await clients.machines.list()
        if let current = (try? await clients.context.dockerContexts())?.first(where: \.isCurrent),
           let docker = DockerContextNaming.machine(of: current.name), machines.contains(where: { $0.name == docker && $0.status == .running }) {
            return docker
        }
        if let running = machines.first(where: { $0.status == .running }) { return running.name }
        throw DeskError(.machineNotFound, "No machine is running", recovery: "Start a machine (cdesk machines start <name>) or pass --machine")
    }
}

/// The yes/no question before a destructive command (like `docker prune`): asks unless `--force` or `--yes`.
@available(macOS 26, *)
public struct ConfirmOptions: ParsableArguments {
    @Flag(name: [.short, .long, .customLong("yes"), .customShort("y")], help: "Do not ask for confirmation.")
    public var force = false
    public init() {}

    /// Replaced by tests: the answer line, nil at end of input.
    nonisolated(unsafe) static var readAnswer: @Sendable () -> String? = { readLine() }

    /// Returns when the person agreed; throws otherwise. With `--json` nothing can be asked, so `--force` is required.
    func confirm(_ question: String, json: Bool) throws {
        if force { return }
        guard !json else {
            throw DeskError(.invalidInput, "Confirmation needed: \(question)", recovery: "Pass --force to run it without asking")
        }
        FileHandle.standardError.write(Data("\(question) [y/N] ".utf8))
        let answer = Self.readAnswer()?.trimmingCharacters(in: .whitespaces).lowercased()
        guard answer == "y" || answer == "yes" else {
            throw DeskError(.cancelled, "Cancelled: nothing was removed", recovery: "Pass --force to run it without asking")
        }
    }
}
