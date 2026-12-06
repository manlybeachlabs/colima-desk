import AppKit
import CastleDesign
import DeskKit
import SwiftUI

// The rows of the containers list, drawn on CastleDesign's `OutlineRow` (the reference list's numbers): a project row with its arrow,
// coloured stack, name and trailing "3/4"; a container row with its coloured image tile, the state dot on the tile, name and image.
// Every row has fixed action slots: slot 0 Delete, slot 1 the state button (Stop, Start or Resume), slot 2 Link on a container with a port.

/// The contract's numbers (docs/contracts, Containers): a row is 48 pt high and an item tile 28 pt.
enum ContainerRowMetrics {
    static let rowHeight: CGFloat = OutlineRowMetrics.pitch
    static let tile: CGFloat = OutlineRowMetrics.itemIcon
}

/// The symbol tile of the detail head (the same coloured tile as the row).
struct RowTile: View {
    let icon: OutlineIcon
    var body: some View {
        Group {
            switch icon {
            case .projectStack(let hue):
                Image(systemName: "square.stack.3d.up.fill").font(.system(size: 19)).symbolRenderingMode(.hierarchical).foregroundStyle(hue.color)
            case .symbol(let symbol, let hue):
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(hue.color)
                    .overlay { Image(systemName: symbol).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white) }
            }
        }
        .frame(width: ContainerRowMetrics.tile, height: ContainerRowMetrics.tile)
        .accessibilityHidden(true)
    }
}

extension ContainersListModel {
    /// A click on a row: ⌘-click adds it to the selection (or takes it out), a plain click selects only it.
    @MainActor static func click(_ row: ContainersSelection) -> ContainersFeature.Action {
        let event = NSApp.currentEvent
        return isCommandClick(eventType: event?.type, flags: event?.modifierFlags ?? []) ? .selectionToggled(row) : .selected(row)
    }

    /// ⌘ counts only on the click's own mouse event. The global modifier state (`NSEvent.modifierFlags`) made an Accessibility press
    /// (VoiceOver, the UI flows) a ⌘-click on a Mac where ⌘ read as held, so the second row joined a multi-selection with no detail
    /// (containers-list step 20 on two Macs: no Logs after switching rows).
    static func isCommandClick(eventType: NSEvent.EventType?, flags: NSEvent.ModifierFlags) -> Bool {
        guard let eventType, [.leftMouseDown, .leftMouseUp].contains(eventType) else { return false }
        return flags.contains(.command)
    }

    /// The icon of a container row: the image's glyph on a tile in the image's colour.
    static func icon(_ container: Container) -> OutlineIcon { .symbol(imageSymbol(container.image), imageHue(container.image)) }
    /// The icon of a project row: a stack in the project's colour.
    static func icon(_ project: ComposeProject) -> OutlineIcon { .projectStack(OutlineHue.project(project.name)) }
}

/// One container row.
struct ContainerRowView: View {
    let container: Container
    let selected: Bool
    let busy: ContainerAction?
    let forceHover: Bool
    /// 0 for a loose container, 1 inside a project.
    var level = 0
    /// The name the row shows: the full name, or inside a Compose group the service (the full name stays in the help tag and the detail).
    var title: String? = nil
    let send: (ContainersFeature.Action) -> Void

    private var slug: String { "containers-row-\(ContainersListModel.slug(container.name))" }

    var body: some View {
        let state = ContainersListModel.stateAction(container)
        let idle = busy == nil
        var actions = [
            OutlineRowAction(slot: 0, symbol: "trash", help: "Delete", id: "\(slug)-delete", isEnabled: idle) { send(.deleteTapped(.container(container.id))) },
            OutlineRowAction(slot: 1, symbol: state.symbol, help: state.title, id: "\(slug)-\(state.suffix)", isEnabled: idle) {
                send(.containerAction(id: container.id, state.action))
            },
        ]
        if ContainersListModel.portURL(container) != nil {
            actions.append(OutlineRowAction(slot: 2, symbol: "link", help: "Open in Browser", id: "\(slug)-open") { send(.openPortTapped(container.id)) })
        }
        return OutlineRow(
            level: level, icon: ContainersListModel.icon(container), stateDot: ContainersListModel.tone(container), title: title ?? container.name,
            subtitle: busy.map { ContainersListModel.progressText($0) + "…" } ?? ContainersListModel.secondLine(container),
            slotCount: 3, actions: actions, busy: busy != nil, selected: selected, hovered: forceHover, id: slug,
            accessibilityLabel: "\(container.name), \(ContainersListModel.stateWord(container)), \(container.image)", help: container.name,
            menu: AnyView(ContainerMenu(container: container, send: send))
        ) { send(ContainersListModel.click(.container(container.id))) }
    }
}

/// The right-click menu of a container row, in the contract's order (docs/contracts/context-menu.md).
struct ContainerMenu: View {
    let container: Container
    let send: (ContainersFeature.Action) -> Void

    var body: some View {
        let id = container.id
        let running = container.state.isRunning
        if running || container.state == .paused {
            Button("Stop") { send(.containerAction(id: id, .stop)) }
        } else {
            Button("Start") { send(.containerAction(id: id, .start)) }
        }
        Button("Restart") { send(.containerAction(id: id, .restart)) }
        Button("Kill") { send(.containerAction(id: id, .kill)) }.disabled(!running && container.state != .paused)
        if container.state == .paused {
            Button("Resume") { send(.containerAction(id: id, .unpause)) }
        } else {
            Button("Pause") { send(.containerAction(id: id, .pause)) }.disabled(container.state != .running)
        }
        Button("Delete…") { send(.deleteTapped(.container(id))) }
        Divider()
        Button("Logs") { send(.openTabTapped(id, .logs)) }
        Button("Terminal") { send(.openTabTapped(id, .terminal)) }.disabled(!running)
        Button("Files") { send(.openTabTapped(id, .files)) }
        if ContainersListModel.portURL(container) != nil {
            Button("Open in Browser") { send(.openPortTapped(id)) }
        }
        Divider()
        Menu("Ports") {
            let ports = ContainersListModel.portMenuItems(container)
            if ports.isEmpty { Button("No Ports") {}.disabled(true) }
            ForEach(Array(ports.enumerated()), id: \.offset) { _, port in
                Button(port.title) { if let url = port.url { send(.openURLTapped(url)) } }.disabled(port.url == nil)
            }
        }
        Menu("Mounts") {
            if container.mounts.isEmpty { Button("No Mounts") {}.disabled(true) }
            ForEach(Array(container.mounts.enumerated()), id: \.offset) { _, mount in
                Button(ContainersListModel.mountMenuTitle(mount)) { send(.revealMountTapped(mount.source)) }.disabled(mount.type != "bind")
            }
        }
        Divider()
        Button("Copy ID") { send(.copyTapped(id, .id)) }
        Button("Copy Name") { send(.copyTapped(id, .name)) }
        Button("Copy Image") { send(.copyTapped(id, .image)) }
        Menu("Copy…") {
            Button("Inspect JSON") { send(.copyTapped(id, .inspectJSON)) }
            Button("docker run Command") { send(.copyTapped(id, .runCommand)) }
        }
    }
}

/// The right-click menu of a project row.
struct GroupMenu: View {
    let project: ComposeProject
    let send: (ContainersFeature.Action) -> Void

    var body: some View {
        Button("Start All") { send(.groupAction(project.name, .start)) }.disabled(project.runningCount == project.containers.count)
        Button("Stop All") { send(.groupAction(project.name, .stop)) }.disabled(project.runningCount == 0)
        Button("Restart All") { send(.groupAction(project.name, .restart)) }
        Divider()
        Button("Logs") { send(.groupLogsTapped(project.name)) }
        Divider()
        Button("Delete Project…") { send(.deleteTapped(.group(project.name))) }
    }
}

/// One Compose project row.
struct GroupRowView: View {
    let project: ComposeProject
    let open: Bool
    let selected: Bool
    let forceHover: Bool
    let send: (ContainersFeature.Action) -> Void

    private var slug: String { "containers-group-\(ContainersListModel.slug(project.name))" }

    var body: some View {
        let state = ContainersListModel.groupStateAction(project)
        let count = ContainersListModel.projectCount(project)
        OutlineRow(
            level: 0,
            disclosure: OutlineDisclosure(isOpen: open, id: "\(slug)-toggle", label: open ? "Fold \(project.name)" : "Unfold \(project.name)") {
                send(.groupToggled(project.name))
            },
            icon: ContainersListModel.icon(project), title: project.name, trailing: count, trailingID: "\(slug)-count", slotCount: 2,
            actions: [
                OutlineRowAction(slot: 0, symbol: "trash", help: "Delete Project", id: "\(slug)-delete") { send(.deleteTapped(.group(project.name))) },
                OutlineRowAction(slot: 1, symbol: state.symbol, help: state.title, id: "\(slug)-\(state.suffix)") { send(.groupAction(project.name, state.action)) },
            ],
            selected: selected, hovered: forceHover, id: slug,
            accessibilityLabel: "\(project.name), Compose project, \(ContainersListModel.groupSubtitle(project))",
            menu: AnyView(GroupMenu(project: project, send: send))
        ) { send(ContainersListModel.click(.group(project.name))) }
    }
}
