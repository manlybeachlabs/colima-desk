import CastleDesign
import DeskKit
import Foundation

// Pure rules of the containers list: search, filter, grouping, visible order, words and tones.
// The search match, the browsable port URL, the port text and the progress words are copied from colima-desktop (MIT):
// MainWindowModel.groups, Container.PortBinding.browsableURL / displayText, ContainerAction.progressText.

/// Which containers the list shows.
public enum ContainersFilter: String, CaseIterable, Equatable, Sendable {
    case all, running

    public var title: String {
        switch self {
        case .all: "All"
        case .running: "Running"
        }
    }
}

/// What is selected in the list: one container or one Compose group.
public enum ContainersSelection: Hashable, Sendable {
    case container(String)
    case group(String)
}

/// What a delete confirm would remove.
public enum ContainersDeleteTarget: Equatable, Sendable {
    case container(id: String, name: String, running: Bool)
    case group(name: String, ids: [String], anyRunning: Bool)

    public var title: String {
        switch self {
        case .container(_, let name, _): "Delete \(name)?"
        case .group(let name, let ids, _): "Delete \(name) and its \(ids.count) containers?"
        }
    }

    public var message: String {
        switch self {
        case .container(_, _, let running):
            running ? "The container is running. It is stopped and removed; its volumes stay." : "The container is removed; its volumes stay."
        case .group:
            "Every container of the group is stopped and removed; its volumes stay."
        }
    }
}

/// The list as the view draws it.
public struct ContainersListContent: Equatable, Sendable {
    public var projects: [ComposeProject]
    public var loose: [Container]

    public var isEmpty: Bool { projects.isEmpty && loose.isEmpty }
}

public enum ContainersListModel {
    /// Whether a container matches the search term (name, image or Compose project), ignoring case.
    public static func matches(_ container: Container, search: String) -> Bool {
        let term = search.trimmingCharacters(in: .whitespaces)
        guard !term.isEmpty else { return true }
        return [container.name, container.image, container.composeProject ?? ""].contains { $0.localizedCaseInsensitiveContains(term) }
    }

    /// The containers that pass the search and the filter, grouped.
    public static func content(_ containers: [Container], search: String, filter: ContainersFilter) -> ContainersListContent {
        let shown = containers.filter { matches($0, search: search) && (filter == .all || $0.state.isRunning) }
        let grouped = ComposeProject.group(shown)
        // The working folder comes from every member, not only the shown ones.
        let all = ComposeProject.group(containers).projects
        let projects = grouped.projects.map { project in
            var project = project
            project.workingDir = all.first { $0.name == project.name }?.workingDir
            return project
        }
        return ContainersListContent(projects: projects, loose: grouped.loose)
    }

    /// The selectable rows from top to bottom (group rows, then their members when open, then loose containers): the order of the arrow keys.
    public static func visibleOrder(_ content: ContainersListContent, collapsed: Set<String>) -> [ContainersSelection] {
        var order: [ContainersSelection] = []
        for project in content.projects {
            order.append(.group(project.name))
            if !collapsed.contains(project.name) { order += project.containers.map { .container($0.id) } }
        }
        order += content.loose.map { .container($0.id) }
        return order
    }

    /// The row after (or before) `current` in `order`; the first row when nothing is selected; stays at the ends.
    public static func move(_ current: ContainersSelection?, by step: Int, in order: [ContainersSelection]) -> ContainersSelection? {
        guard !order.isEmpty else { return nil }
        guard let current, let index = order.firstIndex(of: current) else { return step >= 0 ? order.first : order.last }
        return order[min(max(index + step, 0), order.count - 1)]
    }

    /// "16 running" (the page subtitle).
    public static func subtitle(_ containers: [Container]) -> String {
        "\(containers.filter { $0.state.isRunning }.count) running"
    }

    /// "4 of 6 running" (a group row).
    /// The toast after a group action: "blog: 3 stopped", "blog: 1 of 4 failed: <first error>", "blog: nothing to start".
    public static func groupResultText(_ name: String, action: String, _ results: [ProjectMemberResult]) -> String {
        let failed = results.filter { $0.outcome == .failed }
        if let first = failed.first {
            return "\(name): \(failed.count) of \(results.count) failed: \(first.error?.message ?? "\(first.name) did not \(action)")"
        }
        let done = results.filter { $0.outcome == .done }.count
        guard done > 0 else { return "\(name): nothing to \(action)" }
        let past = ["start": "started", "stop": "stopped", "restart": "restarted", "kill": "killed", "pause": "paused", "unpause": "resumed", "remove": "deleted"][action] ?? action
        return "\(name): \(done) \(past)"
    }

    public static func groupSubtitle(_ project: ComposeProject) -> String {
        "\(project.runningCount) of \(project.containers.count) running"
    }

    /// The first published TCP port as a browsable URL (`http://localhost:8080`).
    public static func portURL(_ container: Container) -> URL? {
        guard let port = container.ports.first(where: { $0.proto == "tcp" && $0.hostPort != nil }), let host = port.hostPort else { return nil }
        return URL(string: "http://localhost:\(host)")
    }

    /// `8080→80/tcp`, or `5432/tcp` when not published.
    public static func portText(_ port: PortBinding) -> String {
        if let host = port.hostPort { return "\(host)→\(port.containerPort)/\(port.proto)" }
        return "\(port.containerPort)/\(port.proto)"
    }

    /// The tone of a container's state dot.
    public static func tone(_ container: Container) -> Tone {
        switch container.state {
        case .running: container.health == .unhealthy ? .orange : .green
        case .restarting: .accent
        case .paused: .orange
        case .dead: .red
        case .created, .exited, .removing: .gray
        }
    }

    /// The state in words for a screen reader and the Info tab.
    public static func stateWord(_ container: Container) -> String {
        switch container.state {
        case .running: container.health == .unhealthy ? "Running, unhealthy" : "Running"
        case .restarting: "Restarting"
        case .paused: "Paused"
        case .exited: "Stopped"
        case .created: "Created"
        case .removing: "Removing"
        case .dead: "Dead"
        }
    }

    /// The SF Symbol of an image (the row's icon tile): a few well-known images get their own, the rest a box.
    public static func imageSymbol(_ image: String) -> String {
        let name = image.split(separator: "/").last.map { String($0.split(separator: ":").first ?? "") } ?? image
        switch name {
        case "postgres", "mysql", "mariadb", "mongo": return "cylinder.split.1x2"
        case "redis", "memcached": return "bolt.horizontal"
        case "nginx", "httpd", "caddy", "traefik": return "globe"
        case "node", "python", "ruby", "golang": return "chevron.left.forwardslash.chevron.right"
        case "prometheus", "grafana": return "chart.xyaxis.line"
        case "ubuntu", "alpine", "debian", "busybox": return "terminal"
        default: return "shippingbox"
        }
    }

    /// A button on a container row.
    public struct RowAction: Hashable, Sendable {
        public var action: ContainerAction
        public var title: String
        public var symbol: String
        /// The end of its accessibility id: `containers-row-<name>-<suffix>`.
        public var suffix: String
    }

    /// The state buttons of a row: Stop on a running container, Start on a stopped one, and on a paused one Resume (the engine refuses Start
    /// on it) with Stop. Pause is in the context menu and the Container menu.
    public static func rowActions(_ container: Container) -> [RowAction] {
        let stop = RowAction(action: .stop, title: "Stop", symbol: "stop.fill", suffix: "stop")
        switch container.state {
        case .paused: return [RowAction(action: .unpause, title: "Resume", symbol: "play.fill", suffix: "resume"), stop]
        case .running, .restarting: return [stop]
        default: return [RowAction(action: .start, title: "Start", symbol: "play.fill", suffix: "start")]
        }
    }

    /// Progress words for a busy row ("Stopping").
    public static func progressText(_ action: ContainerAction) -> String {
        switch action {
        case .start: "Starting"
        case .stop: "Stopping"
        case .restart: "Restarting"
        case .kill: "Killing"
        case .pause: "Pausing"
        case .unpause: "Resuming"
        }
    }

    /// The id-safe form of a name for accessibility ids.
    public static func slug(_ name: String) -> String {
        name.lowercased().map { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" ? $0 : "-" }.reduce(into: "") { $0.append($1) }
    }

    /// The name of a container row inside a Compose group: the service (`web`), with the replica's own name when two containers share a service.
    static func groupRowName(_ container: Container, in project: ComposeProject) -> String {
        guard let service = container.composeService, !service.isEmpty else { return container.name }
        let siblings = project.containers.filter { $0.composeService == service }.count
        guard siblings > 1 else { return service }
        // `project-service-2` -> `service 2`
        let prefix = "\(project.name)-\(service)-"
        if container.name.hasPrefix(prefix) { return "\(service) \(container.name.dropFirst(prefix.count))" }
        return container.name
    }

    /// The shell the Terminal tab opens in a container.
    static let terminalShell = ["/bin/sh"]

    /// What the Terminal tab says instead of a shell: a container that is not running has none to open.
    static func terminalNote(_ container: Container?) -> String? {
        guard let container, !container.state.isRunning else { return nil }
        return "Start the container first"
    }
}
