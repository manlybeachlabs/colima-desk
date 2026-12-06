import ComposableArchitecture
import Foundation

/// Where docker commands in Terminal go: the current Docker context and, when Colima made it, its machine.
public struct DockerTarget: Equatable, Hashable, Sendable {
    /// The current Docker context; nil when unknown.
    public var contextName: String?
    /// The Colima machine when the context is `colima` or `colima-<name>`.
    public var machine: String?
    /// The words for it ("default", "work", "Docker Desktop", "another Docker app (not Colima)").
    public var words: String

    public init(contextName: String?) {
        self.contextName = contextName
        self.machine = contextName.flatMap(DockerContextNaming.machine(of:))
        self.words = contextName.map(DockerTargetWords.words(context:)) ?? "unknown"
    }

    /// docker commands go to a Colima machine.
    public var isColima: Bool { machine != nil }

    /// docker commands go to this machine.
    public func uses(_ machine: String) -> Bool { self.machine == machine }
}

/// Never print a raw context name: say what it is.
public enum DockerTargetWords {
    /// `colima` → "default", `colima-work` → "work", `desktop-linux` → "Docker Desktop", `orbstack` → "OrbStack",
    /// `default` → "another Docker app (not Colima)", any other → its name.
    public static func words(context: String) -> String {
        if let machine = DockerContextNaming.machine(of: context) { return machine }
        switch context {
        case "desktop-linux": return "Docker Desktop"
        case "orbstack": return "OrbStack"
        case "default": return "another Docker app (not Colima)"
        default: return context
        }
    }
}

extension SharedKey where Self == InMemoryKey<DockerTarget?>.Default {
    /// Where docker commands go: `@Shared(.dockerTarget) var target: DockerTarget?`. nil while unknown: consumers then behave as if docker used
    /// the picked machine.
    public static var dockerTarget: Self {
        Self[.inMemory("dockerTarget"), default: nil]
    }
}
