import ComposableArchitecture
import Foundation

/// Where docker commands in Terminal go: the current Docker context and, when Colima made it, its machine.
public struct DockerTarget: Equatable, Hashable, Sendable {
    /// The current Docker context; nil when unknown.
    public var contextName: String?
    /// The Colima machine when the context is `colima` or `colima-<name>`.
    public var machine: String?
    /// The words for it: a machine's name ("default", "work"), or "not Colima" (Colima Desk names only Colima's machines, never another app).
    public var words: String
    /// The person's choice for docker commands, a Colima context (T7: kept across the machine's stops); nil when never chosen.
    public var chosen: String?
    /// The Docker contexts that exist now (names), for the choice rules.
    public var contexts: [String]

    public init(contextName: String?, chosen: String? = nil, contexts: [String] = []) {
        self.contextName = contextName
        self.machine = contextName.flatMap(DockerContextNaming.machine(of:))
        self.words = contextName.map(DockerTargetWords.words(context:)) ?? "unknown"
        self.chosen = chosen
        self.contexts = contexts
    }

    /// The machine the person chose for docker commands.
    public var chosenMachine: String? { chosen.flatMap(DockerContextNaming.machine(of:)) }

    /// The same target with another stored choice.
    public func choosing(_ chosen: String?) -> DockerTarget {
        DockerTarget(contextName: contextName, chosen: chosen, contexts: contexts)
    }

    /// "default is stopped. docker commands wait for it." (T7: the chosen machine is stopped; its context is kept, docker fails to connect.)
    public static func waitingSentence(machine: String) -> String { "\(machine) is stopped. docker commands wait for it." }

    /// docker commands go to a Colima machine.
    public var isColima: Bool { machine != nil }

    /// docker commands go to this machine.
    public func uses(_ machine: String) -> Bool { self.machine == machine }
}

/// Never print a raw context name, and never another app's name (owner's rule: Colima Desk shows only Colima's state).
public enum DockerTargetWords {
    /// What every context that is not a Colima machine reads.
    public static let notColima = "not Colima"

    /// `colima` → "default", `colima-work` → "work", any other context → "not Colima".
    public static func words(context: String) -> String {
        DockerContextNaming.machine(of: context) ?? notColima
    }
}

/// The person's choice for docker commands (T7). Pure.
public enum DockerChoice {
    /// The new choice to store after a read of docker's contexts; nil keeps the stored one.
    /// - No choice stored yet: a Colima machine that is current is taken (the place docker points is where the person put it).
    /// - Colima removing the chosen machine's context at its stop is not a choice: with the chosen context missing nothing changes (the app
    ///   writes it back, `restores`).
    /// - Otherwise another current context is the person's change outside the app (`docker context use …`): it is followed; a context that
    ///   is not Colima's clears the choice (Colima Desk keeps only Colima machines as targets).
    /// - Nothing is decided while the chosen machine is starting or stopping, or an operation of it runs (Colima writes contexts in steps).
    /// Returns `.some(nil)` to clear.
    public static func adopt(chosen: String?, current: String?, contexts: [String], chosenStatus: MachineStatus?, busy: Bool) -> String?? {
        guard let current, !busy, current != chosen else { return .none }
        let currentIsColima = DockerContextNaming.machine(of: current) != nil
        guard let chosen else { return currentIsColima ? .some(current) : .none }
        if chosenStatus?.isBusy == true { return .none }
        if !contexts.contains(chosen) { return .none }
        return .some(currentIsColima ? current : nil)
    }

    /// The chosen machine is stopped (or failed) with no operation running and Colima removed its context: the app writes it back and makes
    /// it current, so docker commands fail to connect instead of reaching another engine (owner's decision, like Docker Desktop and OrbStack).
    public static func restores(chosen: String?, contexts: [String], chosenStatus: MachineStatus?, busy: Bool) -> String? {
        guard let chosen, let machine = DockerContextNaming.machine(of: chosen), !busy, !contexts.contains(chosen) else { return nil }
        guard chosenStatus == .stopped || chosenStatus == .error else { return nil }
        return machine
    }

    /// Whether a start, restart or edit of `machine` passes `--activate=true`: only for the machine the person chose (D-018 otherwise).
    public static func activates(_ machine: String, chosen: String?) -> Bool {
        chosen == DockerContextNaming.contextName(of: machine)
    }

    /// One operations.log line of a docker context change: "2026-12-07T11:54:05+07:00 docker commands → default (kept while it is stopped)".
    public static func logLine(_ words: String, reason: String?, at date: Date) -> String {
        let stamp = ISO8601DateFormatter.string(from: date, timeZone: .current, formatOptions: [.withInternetDateTime])
        return "\(stamp) docker commands → \(words)\(reason.map { " (\($0))" } ?? "")\n"
    }
}

extension SharedKey where Self == InMemoryKey<String?>.Default {
    /// The person's choice for docker commands (T7, a Colima context name): `@Shared(.dockerChoice) var choice: String?`. The shell is its
    /// only writer (from the stored choice it reads); apart from `dockerTarget`, which other readers rewrite from the bare current context.
    public static var dockerChoice: Self {
        Self[.inMemory("dockerChoice"), default: nil]
    }
}

extension SharedKey where Self == InMemoryKey<DockerTarget?>.Default {
    /// Where docker commands go: `@Shared(.dockerTarget) var target: DockerTarget?`. nil while unknown: consumers then behave as if docker used
    /// the picked machine.
    public static var dockerTarget: Self {
        Self[.inMemory("dockerTarget"), default: nil]
    }
}
