import Foundation

/// What happened to one member of a Compose project when an action ran on the project.
public struct ProjectMemberResult: Equatable, Hashable, Codable, Sendable {
    public enum Outcome: String, Codable, Sendable { case done, skipped, failed }

    public var id: String
    public var name: String
    /// The action as asked (`start`, `stop`, `remove`, ...).
    public var action: String
    public var outcome: Outcome
    /// What was really sent when it differs from the action (a paused member that is started is unpaused).
    public var performed: String?
    public var error: DeskError?

    public init(id: String, name: String, action: String, outcome: Outcome, performed: String? = nil, error: DeskError? = nil) {
        self.id = id
        self.name = name
        self.action = action
        self.outcome = outcome
        self.performed = performed
        self.error = error
    }
}

/// Plans an action on a Compose project: which members it touches and in which order. Pure; the port does the calls.
public enum ComposeProjectPlan {
    /// One call to make: `action` on `member` (`nil` action means skip).
    public struct Step: Equatable, Sendable {
        public var member: Container
        public var action: ContainerAction?
    }

    /// Members with dependencies first. Uses `com.docker.compose.depends_on` (`db:service_started:false,redis:...`), and the creation time
    /// (Compose creates dependencies first) where no dependency says otherwise. The engine lists newest first; `members` may come in any order.
    public static func startOrder(_ members: [Container]) -> [Container] {
        // Oldest first; equal times keep the reverse of the list order (the engine lists newest first).
        let base = members.enumerated().sorted { lhs, rhs in
            lhs.element.created != rhs.element.created ? lhs.element.created < rhs.element.created : lhs.offset > rhs.offset
        }.map(\.element)
        let services = Set(members.compactMap(\.composeService))
        func dependencies(_ container: Container) -> Set<String> {
            let raw = container.labels["com.docker.compose.depends_on"] ?? ""
            let names = raw.split(separator: ",").compactMap { $0.split(separator: ":").first.map(String.init) }
            return Set(names).intersection(services).subtracting([container.composeService ?? ""])
        }
        var placed: [Container] = []
        var done = Set<String>()
        var remaining = base
        while !remaining.isEmpty {
            // The first member whose dependencies all started; on a cycle, the first one left.
            let index = remaining.firstIndex { dependencies($0).isSubset(of: done) } ?? 0
            let next = remaining.remove(at: index)
            placed.append(next)
            if let service = next.composeService, !remaining.contains(where: { $0.composeService == service }) { done.insert(service) }
        }
        return placed
    }

    /// The steps of an action; members already in the target state are skipped, and the order puts dependents first for stop-like actions.
    public static func steps(_ action: ContainerAction, members: [Container]) -> [Step] {
        let ordered = startOrder(members)
        switch action {
        case .start:
            return ordered.map { Step(member: $0, action: $0.state.isRunning ? nil : $0.state == .paused ? .unpause : .start) }
        case .unpause:
            return ordered.map { Step(member: $0, action: $0.state == .paused ? .unpause : nil) }
        case .restart:
            return ordered.map { Step(member: $0, action: .restart) }
        case .stop:
            return ordered.reversed().map { Step(member: $0, action: $0.state.isRunning || $0.state == .paused ? .stop : nil) }
        case .kill:
            return ordered.reversed().map { Step(member: $0, action: $0.state.isRunning ? .kill : nil) }
        case .pause:
            return ordered.reversed().map { Step(member: $0, action: $0.state == .running ? .pause : nil) }
        }
    }

    /// Runs the plan, one member after the other; a member that fails is reported and the rest still run.
    public static func run(_ action: ContainerAction, project: String, members: [Container],
                           perform: @Sendable (ContainerAction, String) async throws -> Void) async throws -> [ProjectMemberResult] {
        guard !members.isEmpty else { throw noProject(project) }
        var results: [ProjectMemberResult] = []
        for step in steps(action, members: members) {
            guard let todo = step.action else {
                results.append(ProjectMemberResult(id: step.member.id, name: step.member.name, action: action.rawValue, outcome: .skipped))
                continue
            }
            do {
                try await perform(todo, step.member.id)
                results.append(ProjectMemberResult(id: step.member.id, name: step.member.name, action: action.rawValue, outcome: .done,
                                                   performed: todo == action ? nil : todo.rawValue))
            } catch {
                results.append(ProjectMemberResult(id: step.member.id, name: step.member.name, action: action.rawValue, outcome: .failed, error: DeskError.wrap(error)))
            }
        }
        return results
    }

    /// Removes every member, dependents first; one that fails is reported and the rest still go.
    public static func remove(project: String, members: [Container], force: Bool,
                              remove: @Sendable (String, Bool) async throws -> Void) async throws -> [ProjectMemberResult] {
        guard !members.isEmpty else { throw noProject(project) }
        var results: [ProjectMemberResult] = []
        for member in startOrder(members).reversed() {
            do {
                try await remove(member.id, force)
                results.append(ProjectMemberResult(id: member.id, name: member.name, action: "remove", outcome: .done))
            } catch {
                results.append(ProjectMemberResult(id: member.id, name: member.name, action: "remove", outcome: .failed, error: DeskError.wrap(error)))
            }
        }
        return results
    }

    public static func noProject(_ name: String) -> DeskError {
        DeskError(.containerNotFound, "No Compose project named \(name)", recovery: "Run cdesk containers ls --all to see the projects")
    }
}

extension DockerPort {
    /// An action on every member of a Compose project (see `ComposeProjectPlan`).
    public func perform(_ action: ContainerAction, project: String) async throws -> [ProjectMemberResult] {
        let members = try await containers().filter { $0.composeProject == project }
        return try await ComposeProjectPlan.run(action, project: project, members: members) { try await perform($0, on: $1) }
    }

    /// Removes every member of a Compose project.
    public func remove(project: String, force: Bool) async throws -> [ProjectMemberResult] {
        let members = try await containers().filter { $0.composeProject == project }
        return try await ComposeProjectPlan.remove(project: project, members: members, force: force) { try await remove($0, force: $1) }
    }
}
