import CastleDesign
import DeskKit
import Foundation

// Pure rules of the containers list: search, filter, grouping, visible order, words and tones.
// The search match, the browsable port URL, the port text and the progress words are copied from colima-desktop (MIT):
// MainWindowModel.groups, Container.PortBinding.browsableURL / displayText, ContainerAction.progressText.

/// Which containers the list shows.
public enum ContainersFilter: String, CaseIterable, Equatable, Sendable {
    case all, running, stopped

    public var title: String {
        switch self {
        case .all: "All"
        case .running: "Running"
        case .stopped: "Stopped"
        }
    }

    func keeps(_ container: Container) -> Bool {
        switch self {
        case .all: true
        case .running: container.state.isRunning
        case .stopped: !container.state.isRunning
        }
    }
}

/// The order of the list (the Sort & Filter menu): projects, their members and loose containers alike.
public enum ContainersSort: String, CaseIterable, Equatable, Sendable {
    /// By name (members by service, then replica): the default.
    case name
    /// Running first, then paused, then the rest; by name inside each.
    case status
    /// Newest first (a project by its newest member).
    case created

    public var title: String {
        switch self {
        case .name: "Name"
        case .status: "Status"
        case .created: "Created"
        }
    }
}

/// What is selected in the list: one container or one Compose group.
public enum ContainersSelection: Hashable, Sendable {
    case container(String)
    case group(String)
}

/// The empty page: docker commands in Terminal go to this machine (or it is not known), or to another place.
public enum ContainersEmptyVariant: Equatable, Sendable {
    case target
    case notTarget(dockerUses: String)
}

/// The buttons of the engine-off state (EngineOffView).
public enum EngineOffAction: Equatable, Sendable {
    case startTapped, tryAgainTapped, createDefaultTapped, customizeTapped, openMachinesTapped, checkAgainTapped
    case showOtherTapped(String)
}

/// What the right-click menu's Copy items put on the clipboard.
public enum ContainersCopy: String, Equatable, Sendable {
    case id, name, image, inspectJSON, runCommand
}

/// What a delete confirm would remove.
public enum ContainersDeleteTarget: Equatable, Sendable {
    case container(id: String, name: String, running: Bool)
    case group(name: String, ids: [String], anyRunning: Bool)
    /// Several rows (Select All, ⌘-click): whole projects by name, and containers outside them by id. Asked once for all.
    case many(projects: [String], ids: [String], anyRunning: Bool)

    public var title: String {
        switch self {
        case .container(_, let name, _): "Delete \(name)?"
        case .group(let name, let ids, _): "Delete \(name) and its \(ids.count) containers?"
        case .many(let projects, let ids, _):
            switch (projects.count, ids.count) {
            case (0, let n): "Delete \(n) containers?"
            case (let p, 0): "Delete \(p) project\(p == 1 ? "" : "s")?"
            case (let p, let n): "Delete \(p) project\(p == 1 ? "" : "s") and \(n) container\(n == 1 ? "" : "s")?"
            }
        }
    }

    public var message: String {
        switch self {
        case .container(_, _, let running):
            // One way to say a delete is permanent (ux A4, M48).
            Sentences.cannotUndo(consequence: running ? "The container is running. It is stopped and deleted; its volumes stay"
                                                      : "The container is deleted; its volumes stay")
        case .group:
            Sentences.cannotUndo(consequence: "Every container of the project is stopped and deleted; its volumes stay")
        case .many(let projects, _, let anyRunning):
            Sentences.cannotUndo(consequence: (anyRunning ? "Running containers are stopped and deleted" : "The containers are deleted")
                                 + (projects.isEmpty ? "" : ", with every container of each project") + "; their volumes stay")
        }
    }
}

/// The list as the view draws it: the active rows first (projects with something running, running or paused containers), then the
/// inactive ones under the fold (owner's last notes T2: projects with nothing running, stopped containers, Kubernetes' own `k8s_*`).
public struct ContainersListContent: Equatable, Sendable {
    public var projects: [ComposeProject]
    public var loose: [Container]
    public var inactiveProjects: [ComposeProject] = []
    public var inactiveLoose: [Container] = []

    public init(projects: [ComposeProject], loose: [Container], inactiveProjects: [ComposeProject] = [], inactiveLoose: [Container] = []) {
        self.projects = projects; self.loose = loose; self.inactiveProjects = inactiveProjects; self.inactiveLoose = inactiveLoose
    }

    public var isEmpty: Bool { projects.isEmpty && loose.isEmpty && inactiveProjects.isEmpty && inactiveLoose.isEmpty }
    /// Nothing active (the page says so above the fold's header).
    public var activeIsEmpty: Bool { projects.isEmpty && loose.isEmpty }
    /// Every project and every loose container, active ones first (the sort's order inside each part).
    public var allProjects: [ComposeProject] { projects + inactiveProjects }
    public var allLoose: [Container] { loose + inactiveLoose }
    /// The fold's count: its rows (a project counts once, as its row).
    public var inactiveCount: Int { inactiveProjects.count + inactiveLoose.count }
}

public enum ContainersListModel {
    /// Whether a container matches the search term (name, image or Compose project), ignoring case.
    public static func matches(_ container: Container, search: String) -> Bool {
        let term = search.trimmingCharacters(in: .whitespaces)
        guard !term.isEmpty else { return true }
        return [container.name, container.image, container.composeProject ?? ""].contains { $0.localizedCaseInsensitiveContains(term) }
    }

    /// The containers that pass the search and the filter, grouped.
    public static func content(_ containers: [Container], search: String, filter: ContainersFilter, sort: ContainersSort = .name) -> ContainersListContent {
        let shown = containers.filter { matches($0, search: search) && filter.keeps($0) }
        let grouped = ComposeProject.group(shown)
        // The working folder comes from every member, not only the shown ones.
        let all = ComposeProject.group(containers).projects
        let projects = grouped.projects.map { project in
            var project = project
            project.workingDir = all.first { $0.name == project.name }?.workingDir
            project.containers = sorted(project.containers, by: sort, members: true)
            return project
        }
        let orderedProjects = sortedProjects(projects, by: sort)
        let orderedLoose = sorted(grouped.loose, by: sort, members: false)
        return ContainersListContent(projects: orderedProjects.filter(isActive), loose: orderedLoose.filter(isActive),
                                     inactiveProjects: orderedProjects.filter { !isActive($0) },
                                     // The person's own stopped containers before Kubernetes' (k3s's pods are many and read alike).
                                     inactiveLoose: orderedLoose.filter { !isActive($0) && !isKubernetes($0) } + orderedLoose.filter(isKubernetes))
    }

    /// The fold's words (owner's last notes T2): "Stopped" (stopped containers, projects with nothing running, Kubernetes' own containers).
    public static let inactiveTitle = "Stopped"
    /// The line above the fold when nothing is active.
    public static let noneActiveText = "No container is running."

    /// Kubernetes' own containers (k3s's pods on the Docker runtime: `k8s_<container>_<pod>_…`, `k8s_POD_…`): they belong to Pods, so they
    /// always sit in the fold, running or not.
    public static func isKubernetes(_ container: Container) -> Bool {
        container.name.hasPrefix("k8s_") || container.labels["io.kubernetes.pod.name"] != nil
    }

    /// An active container: running, restarting or paused, and not Kubernetes' own.
    public static func isActive(_ container: Container) -> Bool {
        !isKubernetes(container) && (container.state.isRunning || container.state == .paused)
    }

    /// An active project: one of its containers is active.
    public static func isActive(_ project: ComposeProject) -> Bool { project.containers.contains(where: isActive) }

    /// Containers in the chosen order; members of a project by service (and replica) when sorted by name.
    static func sorted(_ containers: [Container], by sort: ContainersSort, members: Bool) -> [Container] {
        switch sort {
        case .name:
            return members ? sortedMembers(containers) : containers.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        case .status:
            let byName = sorted(containers, by: .name, members: members)
            return byName.enumerated().sorted { a, b in
                let ra = statusRank(a.element), rb = statusRank(b.element)
                return ra != rb ? ra < rb : a.offset < b.offset
            }.map(\.element)
        case .created:
            let byName = sorted(containers, by: .name, members: members)
            return byName.enumerated().sorted { a, b in
                a.element.created != b.element.created ? a.element.created > b.element.created : a.offset < b.offset
            }.map(\.element)
        }
    }

    /// Projects in the chosen order: by name, running ones first, or the newest member first.
    static func sortedProjects(_ projects: [ComposeProject], by sort: ContainersSort) -> [ComposeProject] {
        let byName = projects.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        switch sort {
        case .name:
            return byName
        case .status:
            func rank(_ p: ComposeProject) -> Int { p.containers.map(statusRank).min() ?? 3 }
            return byName.enumerated().sorted { a, b in rank(a.element) != rank(b.element) ? rank(a.element) < rank(b.element) : a.offset < b.offset }.map(\.element)
        case .created:
            func newest(_ p: ComposeProject) -> Date { p.containers.map(\.created).max() ?? .distantPast }
            return byName.enumerated().sorted { a, b in newest(a.element) != newest(b.element) ? newest(a.element) > newest(b.element) : a.offset < b.offset }.map(\.element)
        }
    }

    /// 0 running, 1 paused, 2 created or restarting, 3 stopped.
    static func statusRank(_ container: Container) -> Int {
        switch container.state {
        case .running: 0
        case .paused: 1
        case .restarting, .created: 2
        default: 3
        }
    }

    /// The selectable rows from top to bottom (group rows, then their members when open, then loose containers; then the fold's rows
    /// when it shows): the order of the arrow keys.
    public static func visibleOrder(_ content: ContainersListContent, collapsed: Set<String>, inactiveShown: Bool = true) -> [ContainersSelection] {
        var order: [ContainersSelection] = []
        for project in content.projects {
            order.append(.group(project.name))
            if isOpen(project.name, inactive: false, collapsed: collapsed) { order += project.containers.map { .container($0.id) } }
        }
        order += content.loose.map { .container($0.id) }
        guard inactiveShown else { return order }
        for project in content.inactiveProjects {
            order.append(.group(project.name))
            if isOpen(project.name, inactive: true, collapsed: collapsed) { order += project.containers.map { .container($0.id) } }
        }
        order += content.inactiveLoose.map { .container($0.id) }
        return order
    }

    /// Whether a project row shows its members. An active project is open unless folded (its name in `collapsed`); a project with nothing
    /// running is folded unless the person opened it (`+<name>` in `collapsed`), so the fold stays short (owner's last notes T2).
    public static func isOpen(_ project: String, inactive: Bool, collapsed: Set<String>) -> Bool {
        inactive ? collapsed.contains(openedMark + project) : !collapsed.contains(project)
    }

    /// The mark of a project with nothing running that the person opened (kept with the folded names).
    public static let openedMark = "+"

    /// The row after (or before) `current` in `order`; the first row when nothing is selected; stays at the ends.
    public static func move(_ current: ContainersSelection?, by step: Int, in order: [ContainersSelection]) -> ContainersSelection? {
        guard !order.isEmpty else { return nil }
        guard let current, let index = order.firstIndex(of: current) else { return step >= 0 ? order.first : order.last }
        return order[min(max(index + step, 0), order.count - 1)]
    }

    /// The label of Colima Desk's own helper containers (DeskEngine's `VolumeHelper.label`): never a row, a count or a group member.
    public static let helperLabel = "cx.castle.colima-desk.helper"

    /// The list without the app's helper containers.
    public static func withoutHelpers(_ containers: [Container]) -> [Container] {
        containers.filter { $0.labels[helperLabel] == nil }
    }

    /// The detail column while several rows are selected: "2 projects and 3 containers selected".
    public static func multiSelectionText(_ rows: Set<ContainersSelection>) -> String {
        let projects = rows.filter { if case .group = $0 { true } else { false } }.count
        let containers = rows.count - projects
        let parts = [projects > 0 ? "\(projects) project\(projects == 1 ? "" : "s")" : nil,
                     containers > 0 ? "\(containers) container\(containers == 1 ? "" : "s")" : nil].compactMap { $0 }
        return parts.joined(separator: " and ") + " selected"
    }

    /// The step line while Docker comes up after a start (the starting state of T12).
    public static let dockerStartingStep = MachineStep.docker.runningTitle

    /// "16 running" (the page subtitle).
    public static func subtitle(_ containers: [Container]) -> String {
        "\(containers.filter { $0.state.isRunning }.count) running"
    }

    /// The empty page's title and line (synthesis §5 words).
    public static func emptyWords(machine: String, _ variant: ContainersEmptyVariant) -> (title: String, line: String) {
        switch variant {
        case .target:
            ("No containers on \(machine)", "Run one with docker run or docker compose up in Terminal and it shows up here.")
        case .notTarget(let uses):
            ("No containers on \(machine)", "docker commands in Terminal go to \(uses), so docker run won't show up here.")
        }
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

    /// The one state button of a row (its slot never moves): Stop on a running container, Start on a stopped one, Resume on a paused one
    /// (the engine refuses Start on it; Stop and Pause are in the right-click menu and the Container menu).
    public static func stateAction(_ container: Container) -> RowAction {
        switch container.state {
        case .paused: RowAction(action: .unpause, title: "Resume", symbol: "play.fill", suffix: "resume")
        case .running, .restarting: RowAction(action: .stop, title: "Stop", symbol: "stop.fill", suffix: "stop")
        default: RowAction(action: .start, title: "Start", symbol: "play.fill", suffix: "start")
        }
    }

    /// The state button of a project row: Stop All while any member runs, else Start All (same slot).
    public static func groupStateAction(_ project: ComposeProject) -> RowAction {
        project.runningCount > 0
            ? RowAction(action: .stop, title: "Stop All", symbol: "stop.fill", suffix: "stop")
            : RowAction(action: .start, title: "Start All", symbol: "play.fill", suffix: "start")
    }

    /// The trailing count of a project row: running of all, "3/4".
    public static func projectCount(_ project: ComposeProject) -> String {
        "\(project.runningCount)/\(project.containers.count)"
    }

    /// The line under a container's name: the image, with the state first when it is paused or unhealthy ("Paused · nginx:1.27").
    public static func secondLine(_ container: Container) -> String {
        switch container.state {
        case .paused: return "Paused · \(container.image)"
        case .running where container.health == .unhealthy: return "Unhealthy · \(container.image)"
        default: return container.image
        }
    }

    /// Members of a project in `docker compose ps` order: by service, then replica number, then name.
    public static func sortedMembers(_ containers: [Container]) -> [Container] {
        containers.sorted { a, b in
            let sa = a.composeService ?? a.name, sb = b.composeService ?? b.name
            if sa != sb { return sa.localizedStandardCompare(sb) == .orderedAscending }
            let ra = replica(a), rb = replica(b)
            if ra != rb { return ra < rb }
            return a.name.localizedStandardCompare(b.name) == .orderedAscending
        }
    }

    /// The replica number: the compose label, else the name's last `-N`, else 0.
    static func replica(_ container: Container) -> Int {
        if let label = container.labels["com.docker.compose.container-number"], let n = Int(label) { return n }
        if let last = container.name.split(separator: "-").last, let n = Int(last) { return n }
        return 0
    }

    /// The colour of a container's icon: from its image name (so every postgres looks alike).
    public static func imageHue(_ image: String) -> OutlineHue {
        OutlineHue.of(image.split(separator: "/").last.map { String($0.split(separator: ":").first ?? "") } ?? image)
    }

    /// The Ports submenu entries: "8080 → 80" (published) or "5432/tcp" (not published), with the URL to open when published over TCP.
    public static func portMenuItems(_ container: Container) -> [(title: String, url: URL?)] {
        container.ports.map { port in
            if let host = port.hostPort {
                return ("\(host) → \(port.containerPort)" + (port.proto == "tcp" ? "" : "/\(port.proto)"), port.proto == "tcp" ? URL(string: "http://localhost:\(host)") : nil)
            }
            return ("\(port.containerPort)/\(port.proto)", nil)
        }
    }

    /// The Mounts submenu entries: "/data ← pgdata" (destination, source).
    public static func mountMenuTitle(_ mount: ContainerMount) -> String {
        "\(mount.destination) ← \(mount.source)"
    }

    /// A `docker run` line that makes the container again (name, ports, env, mounts, restart policy, entrypoint, image, command).
    public static func runCommand(_ details: ContainerDetails) -> String {
        let c = details.container
        var parts = ["docker", "run", "-d", "--name", shellQuote(c.name)]
        for port in c.ports {
            guard let host = port.hostPort else { continue }
            parts += ["-p", "\(host):\(port.containerPort)" + (port.proto == "tcp" ? "" : "/\(port.proto)")]
        }
        for env in details.env { parts += ["-e", shellQuote(env)] }
        for mount in c.mounts where mount.type == "bind" || mount.type == "volume" {
            parts += ["-v", shellQuote("\(mount.source):\(mount.destination)" + (mount.readOnly ? ":ro" : ""))]
        }
        if !details.restartPolicy.isEmpty, details.restartPolicy != "no" { parts += ["--restart", details.restartPolicy] }
        if details.workingDir != "/", !details.workingDir.isEmpty { parts += ["-w", shellQuote(details.workingDir)] }
        if !details.entrypoint.isEmpty { parts += ["--entrypoint", shellQuote(details.entrypoint.joined(separator: " "))] }
        parts.append(shellQuote(c.image))
        parts += details.command.map(shellQuote)
        return parts.joined(separator: " ")
    }

    /// The container's details as pretty JSON (sorted keys, ISO dates).
    public static func inspectJSON(_ details: ContainerDetails) throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        encoder.dateEncodingStrategy = .iso8601
        return String(decoding: try encoder.encode(details), as: UTF8.self)
    }

    /// Single quotes around a word that has a character the shell would read.
    static func shellQuote(_ word: String) -> String {
        let safe = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_./:=@%+,"))
        if !word.isEmpty, word.unicodeScalars.allSatisfy({ safe.contains($0) }) { return word }
        return "'" + word.replacingOccurrences(of: "'", with: "'\\''") + "'"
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
