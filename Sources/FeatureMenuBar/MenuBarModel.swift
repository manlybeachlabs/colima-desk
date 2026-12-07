import DeskKit
import Foundation

/// The four states of the status icon.
public enum IconState: String, Equatable, Sendable, CaseIterable {
    case running, changing, stopped, error

    /// VoiceOver text and tooltip (from colima-desktop's `StatusIconRenderer`, MIT).
    public var accessibilityText: String {
        switch self {
        case .running: "Colima running"
        case .changing: "Colima changing state"
        case .stopped: "Colima stopped"
        case .error: "Colima error"
        }
    }
}

/// "work · Creating… 1:12".
public func creatingTitle(_ create: DeskOperation, now: Date) -> String {
    "\(shortened(create.machine)) · Creating… \(ElapsedText.format(now.timeIntervalSince(create.started)))"
}

/// The word a machine row shows for its state.
public func stateWord(_ status: MachineStatus) -> String {
    switch status {
    case .running: "Running"
    case .stopped: "Stopped"
    case .starting: "Starting…"
    case .stopping: "Stopping…"
    case .error: "Error"
    }
}

/// Which item a machine row offers.
public enum RowItem: Equatable, Sendable {
    case start, stop, none

    public static func of(_ status: MachineStatus) -> RowItem {
        switch status {
        case .running: .stop
        case .stopped, .error: .start
        case .starting, .stopping: .none
        }
    }

    public var title: String? {
        switch self {
        case .start: "Start"
        case .stop: "Stop"
        case .none: nil
        }
    }
}

/// The Dock icon shows only while a window is open (the activation policy the app root applies).
public enum DockPolicy: Equatable, Sendable {
    case regular, accessory

    public static func forWindowCount(_ count: Int) -> DockPolicy { count > 0 ? .regular : .accessory }
}

// MARK: - The running containers (T9)

/// One running container as the menu lists it.
public struct MenuContainer: Equatable, Identifiable, Sendable {
    public var id: String
    public var name: String
    public var machine: String
    public var project: String?
    /// The published TCP ports on this Mac, each once, in order: one "Open in Browser" item per port.
    public var ports: [Int]
    /// The container port of each published one (443 opens with https).
    var securePorts: Set<Int>

    public init(_ container: Container, machine: String) {
        id = container.id
        name = container.name
        self.machine = machine
        project = container.composeProject
        var seen = Set<Int>(), ports = [Int](), secure = Set<Int>()
        for port in container.ports where port.proto == "tcp" {
            guard let host = port.hostPort, seen.insert(host).inserted else { continue }
            ports.append(host)
            if port.containerPort == 443 { secure.insert(host) }
        }
        self.ports = ports
        securePorts = secure
    }

    /// "localhost:8080".
    public static func portTitle(_ port: Int) -> String { "localhost:\(port)" }

    /// The address Open in Browser opens: https for a published 443, else http.
    public func url(_ port: Int) -> URL { URL(string: "\(securePorts.contains(port) ? "https" : "http")://localhost:\(port)")! }
}

/// One entry of the Containers section: a Compose project (a submenu of its containers) or a lone container (a submenu of its items).
public enum MenuEntry: Equatable, Identifiable, Sendable {
    case project(name: String, machine: String, containers: [MenuContainer])
    case container(MenuContainer)

    public var id: String {
        switch self {
        case let .project(name, machine, _): "\(machine)/project/\(name)"
        case let .container(container): "\(container.machine)/\(container.id)"
        }
    }

    public var containerCount: Int {
        switch self {
        case let .project(_, _, containers): containers.count
        case .container: 1
        }
    }
}

/// The running containers of one running machine.
public struct MenuMachineGroup: Equatable, Identifiable, Sendable {
    public var machine: String
    public var entries: [MenuEntry]
    /// The machine's containers have not been read yet, or the read failed with nothing known: no "No containers running" for it.
    public var unknown: Bool
    public var id: String { machine }
}

/// The Containers section of the status menu: one group per running machine (a header per machine when more than one runs), at most
/// `limit` entries, then "N more in Colima Desk…".
public struct MenuContainersSection: Equatable, Sendable {
    public var groups: [MenuMachineGroup]
    /// More than one machine runs: each group shows under its machine's name.
    public var showsMachineHeaders: Bool
    /// The running containers the menu does not list (shown as "N more in Colima Desk…").
    public var hiddenCount: Int
    public var isEmpty: Bool { groups.allSatisfy { $0.entries.isEmpty } }

    public static let limit = 10

    /// Kubernetes' own containers (k8s_*) belong to Pods: the Kubernetes line counts them, the Containers section does not.
    public static func listed(_ container: Container) -> Bool { container.state.isRunning && !container.name.hasPrefix("k8s_") }

    /// Builds the section from the machines (in their order) and the last known containers of each; stopped machines are left out.
    public static func build(machines: [Machine], containers: [String: [Container]], limit: Int = limit) -> MenuContainersSection {
        let running = machines.filter { $0.status == .running }
        var left = limit, hidden = 0
        var groups: [MenuMachineGroup] = []
        for machine in running {
            guard let known = containers[machine.name] else {
                groups.append(MenuMachineGroup(machine: machine.name, entries: [], unknown: true))
                continue
            }
            let shown = known.filter(listed).map { MenuContainer($0, machine: machine.name) }
            var byProject: [String: [MenuContainer]] = [:]
            var lone: [MenuContainer] = []
            for container in shown {
                if let project = container.project { byProject[project, default: []].append(container) } else { lone.append(container) }
            }
            let all: [MenuEntry] = byProject.keys.sorted { $0.localizedStandardCompare($1) == .orderedAscending }.map {
                .project(name: $0, machine: machine.name, containers: (byProject[$0] ?? []).sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending })
            } + lone.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }.map { .container($0) }
            let kept = Array(all.prefix(left))
            hidden += all.dropFirst(kept.count).reduce(0) { $0 + $1.containerCount }
            left -= kept.count
            groups.append(MenuMachineGroup(machine: machine.name, entries: kept, unknown: false))
        }
        return MenuContainersSection(groups: groups, showsMachineHeaders: running.count > 1, hiddenCount: hidden)
    }
}

/// "3 containers", "1 container".
public func containersWord(_ count: Int) -> String { "\(count) container\(count == 1 ? "" : "s")" }

/// The Kubernetes line: "Kubernetes: 6 pods running" (with the machine's name when more than one machine runs Kubernetes).
public func kubernetesTitle(machine: String?, running: Int) -> String {
    "Kubernetes\(machine.map { " on \(shortened($0))" } ?? ""): \(running) pod\(running == 1 ? "" : "s") running"
}

/// The items of a machine's submenu, in order.
public enum MachineItem: String, Equatable, Sendable {
    case start, stop, restart, useForDocker, open

    public var title: String {
        switch self {
        case .start: "Start"
        case .stop: "Stop"
        case .restart: "Restart"
        case .useForDocker: "Use for docker commands"
        case .open: "Open in Colima Desk"
        }
    }

    public static let allTitles = [MachineItem.start, .stop, .restart, .useForDocker, .open].map(\.title)

    /// Start or Stop (none while it changes), Restart while it runs, Use for docker commands while it runs, Open in Colima Desk.
    public static func items(for status: MachineStatus, busy: Bool) -> [MachineItem] {
        var items: [MachineItem] = []
        if !busy, let first = RowItem.of(status).title { items.append(first == "Start" ? .start : .stop) }
        if !busy, status == .running { items.append(.restart) }
        if status == .running { items.append(.useForDocker) }
        items.append(.open)
        return items
    }
}

/// The tab of a container's page the menu's Logs and Terminal open (the raw value is the containers page's tab name).
public enum MenuContainerTab: String, Equatable, Sendable {
    case logs, terminal

    /// The navigation selection "<id>?tab=logs" the app root hands to the Containers page.
    public func selection(_ id: String) -> String { "\(id)?tab=\(rawValue)" }

    /// The container id and tab of a selection "<id>?tab=logs"; nil for any other selection.
    public static func parse(_ selection: String?) -> (id: String, tab: String)? {
        guard let selection, let mark = selection.range(of: "?tab=") else { return nil }
        let id = String(selection[..<mark.lowerBound]), tab = String(selection[mark.upperBound...])
        return id.isEmpty || tab.isEmpty ? nil : (id, tab)
    }
}
