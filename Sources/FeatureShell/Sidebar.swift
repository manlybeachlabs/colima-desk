import CastleDesign
import DeskKit

/// A group of the sidebar (a small header over its rows). About and Settings sit under the groups, at the foot.
public enum SidebarGroup: String, CaseIterable, Equatable, Sendable {
    case docker, kubernetes, linux, general

    public var title: String {
        switch self {
        case .docker: "Docker"
        case .kubernetes: "Kubernetes"
        // "Colima", not OrbStack's "Linux": the machines are where Docker runs (D-038, T1).
        case .linux: "Colima"
        case .general: "General"
        }
    }

    /// The rows of the group, in order.
    public var items: [SidebarItem] { SidebarItem.allCases.filter { $0.group == self } }
}

/// One row of the sidebar. Its raw value is the row's slug: the row's accessibility id is `sidebar-<slug>`.
/// Pods and Services are two rows of one page (`Page.kubernetes`).
public enum SidebarItem: String, CaseIterable, Equatable, Hashable, Codable, Sendable {
    case containers, volumes, images, networks, pods, services, machines, monitor, commands, about, settings

    public var title: String {
        switch self {
        case .containers: "Containers"
        case .volumes: "Volumes"
        case .images: "Images"
        case .networks: "Networks"
        case .pods: "Pods"
        case .services: "Services"
        case .machines: "Machines"
        case .monitor: "Activity Monitor"
        case .commands: "Commands"
        case .about: "About"
        case .settings: "Settings"
        }
    }

    /// The line icon (SF Symbol), drawn in the accent.
    public var symbol: String {
        switch self {
        case .containers: "shippingbox"
        case .volumes: "externaldrive"
        case .images: "square.stack.3d.up"
        case .networks: "network"
        case .pods: "circle.hexagongrid"
        case .services: "point.3.connected.trianglepath.dotted"
        case .machines: "server.rack"
        case .monitor: "gauge.with.dots.needle.33percent"
        case .commands: "terminal"
        case .about: "info.circle"
        case .settings: "gearshape"
        }
    }

    /// The group the row sits in; nil for About and Settings (at the foot, About just above Settings: D-041).
    public var group: SidebarGroup? {
        switch self {
        case .containers, .volumes, .images, .networks: .docker
        case .pods, .services: .kubernetes
        case .machines: .linux
        case .monitor, .commands: .general
        case .about, .settings: nil
        }
    }

    /// The page the row shows.
    public var page: Page {
        switch self {
        case .containers: .containers
        case .volumes: .volumes
        case .images: .images
        case .networks: .networks
        case .pods, .services: .kubernetes
        case .machines: .machines
        case .monitor: .monitor
        case .commands: .commands
        case .about: .about
        case .settings: .settings
        }
    }

    /// The key with Command that shows the row: 1 to 9 in sidebar order, comma for Settings; none for About (the app menu's
    /// About Colima Desk opens it, as in Calendar Desk).
    public var shortcutKey: String {
        switch self {
        case .settings: ","
        case .about: ""
        default: String((SidebarItem.allCases.firstIndex(of: self) ?? 0) + 1)
        }
    }

    /// The row's tooltip: its title and its key ("Images (⌘3)"), the title alone without a key.
    public var helpText: String { shortcutKey.isEmpty ? title : "\(title) (⌘\(shortcutKey))" }

    /// Pages whose content depends on the chosen machine (they show the picker's machine).
    public var followsMachine: Bool { group == .docker || group == .kubernetes }

    /// The row a navigation request lands on: a kubernetes request for `services/…` lands on Services, any other on Pods.
    public static func item(for request: NavigationRequest) -> SidebarItem {
        switch request.page {
        case .containers: .containers
        case .volumes: .volumes
        case .images: .images
        case .networks: .networks
        case .kubernetes: (request.selection?.hasPrefix("services") ?? false) ? .services : .pods
        case .machines: .machines
        case .monitor: .monitor
        case .commands: .commands
        case .about: .about
        case .settings: .settings
        }
    }
}

// MARK: - Machine state in words

extension MachineStatus {
    /// The state word the picker shows ("Running").
    public var word: String {
        switch self {
        case .running: "Running"
        case .stopped: "Stopped"
        case .starting: "Starting"
        case .stopping: "Stopping"
        case .error: "Error"
        }
    }

    /// The colour of the state dot.
    public var tone: Tone {
        switch self {
        case .running: .green
        case .starting, .stopping: .orange
        case .stopped: .gray
        case .error: .red
        }
    }
}
