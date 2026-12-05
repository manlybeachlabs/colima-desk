import CastleDesign
import DeskKit
import SwiftUI

// The rows of the containers list. The look is Castle's `ListRow` (symbol tile, name, one line under it, trailing view; grey fill when selected,
// hover fill under the pointer), copied here and split so the row's own actions are separate controls a screen reader and the smoke can press
// (Castle's `ListRow` combines its children into one element).

/// The contract's numbers: a row is 48 pt high and its icon tile 28 pt (docs/contracts, Containers).
enum ContainerRowMetrics {
    static let rowHeight: CGFloat = 48
    static let tile: CGFloat = 28
}

/// The chrome of one row: padding, minimum height, selected and hover fills (copied from Castle `ListRow`).
struct RowChrome: ViewModifier {
    @Environment(\.palette) private var p
    let selected: Bool
    let hovered: Bool
    func body(content: Content) -> some View {
        content
            .padding(.vertical, 6).padding(.horizontal, CastleSpace.s)
            .frame(minHeight: ContainerRowMetrics.rowHeight)
            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(selected ? p.text.opacity(0.09) : hovered ? p.rowHover : .clear))
            .overlay { if selected { RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).strokeBorder(p.rowSelectedOutline, lineWidth: 2) } }
    }
}

/// The symbol tile at the front of a row (copied from Castle `ListRow`).
struct RowTile: View {
    @Environment(\.palette) private var p
    let symbol: String
    let selected: Bool
    var body: some View {
        Image(systemName: symbol).font(.system(size: CastleScale.body)).foregroundStyle(p.text2)
            .frame(width: ContainerRowMetrics.tile, height: ContainerRowMetrics.tile)
            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(selected ? p.text.opacity(0.08) : p.fill))
    }
}

/// A round icon button of a row (open, start, stop, delete).
struct RowActionButton: View {
    @Environment(\.palette) private var p
    let title: String
    let symbol: String
    let id: String
    let selected: Bool
    var destructive = false
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: CastleScale.body, weight: .medium))
                .foregroundStyle(destructive ? p.redInk : p.text2)
                .frame(width: 26, height: 26)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(title)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
    }
}

/// One container row: image tile, name, image:tag (or what it is doing), state dot; every row: open port, start or stop, delete.
struct ContainerRowView: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    let container: Container
    let selected: Bool
    let busy: ContainerAction?
    let forceHover: Bool
    /// The name the row shows: the full name, or inside a Compose group the service (the full name stays in the help tag and the detail).
    var title: String? = nil
    let send: (ContainersFeature.Action) -> Void
    @State private var hover = false

    private var slug: String { "containers-row-\(ContainersListModel.slug(container.name))" }

    var body: some View {
        let showsActions = busy == nil
        let url = ContainersListModel.portURL(container)
        HStack(spacing: CastleSpace.s) {
            Button { send(.selected(.container(container.id))) } label: {
                HStack(spacing: CastleSpace.s) {
                    RowTile(symbol: ContainersListModel.imageSymbol(container.image), selected: selected)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title ?? container.name).font(.castle(.body, .medium)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
                        Text(busy.map { ContainersListModel.progressText($0) + "…" } ?? container.image)
                            .font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
                    }
                    Spacer(minLength: CastleSpace.xs)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(container.name)
            .accessibilityLabel("\(container.name), \(ContainersListModel.stateWord(container)), \(container.image)")
            .accessibilityAddTraits(selected ? [.isSelected] : [])
            .accessibilityIdentifier(slug)

            if showsActions {
                if url != nil {
                    RowActionButton(title: "Open Port", symbol: "link", id: "\(slug)-open", selected: selected) { send(.openPortTapped(container.id)) }
                }
                ForEach(ContainersListModel.rowActions(container), id: \.self) { action in
                    RowActionButton(title: action.title, symbol: action.symbol, id: "\(slug)-\(action.suffix)", selected: selected) {
                        send(.containerAction(id: container.id, action.action))
                    }
                }
                RowActionButton(title: "Delete", symbol: "trash", id: "\(slug)-delete", selected: selected, destructive: true) { send(.deleteTapped(.container(container.id))) }
            }
            if busy != nil {
                Group {
                    // ProgressView does not draw in an offscreen render.
                    if isStatic { Image(systemName: "ellipsis").font(.castle(.body, .semibold)).foregroundStyle(p.text2) }
                    else { ProgressView().controlSize(.small) }
                }
                .accessibilityLabel("Busy")
            }
            Group {
                StatusDot(ContainersListModel.tone(container))
            }
            .accessibilityHidden(true)
        }
        .modifier(RowChrome(selected: selected, hovered: hover || forceHover))
        .onHover { hover = $0 }
        .contextMenu { ContainerMenu(container: container, send: send) }
    }
}

/// The right-click menu of a container row.
struct ContainerMenu: View {
    let container: Container
    let send: (ContainersFeature.Action) -> Void
    var body: some View {
        Button("Start") { send(.containerAction(id: container.id, .start)) }.disabled(container.state.isRunning || container.state == .paused)
        Button("Stop") { send(.containerAction(id: container.id, .stop)) }.disabled(!container.state.isRunning && container.state != .paused)
        if container.state == .paused {
            Button("Resume") { send(.containerAction(id: container.id, .unpause)) }
        } else {
            Button("Pause") { send(.containerAction(id: container.id, .pause)) }.disabled(container.state != .running)
        }
        Button("Restart") { send(.containerAction(id: container.id, .restart)) }
        Divider()
        Button("Open Port") { send(.openPortTapped(container.id)) }.disabled(ContainersListModel.portURL(container) == nil)
        Button("Copy ID") { send(.copyIDTapped(container.id)) }
        Divider()
        Button("Delete…", role: .destructive) { send(.deleteTapped(.container(container.id))) }
    }
}

/// One Compose group row: fold arrow, project icon, name, "N of M running"; every row: start, stop, delete the group.
struct GroupRowView: View {
    @Environment(\.palette) private var p
    let project: ComposeProject
    let open: Bool
    let selected: Bool
    let forceHover: Bool
    let send: (ContainersFeature.Action) -> Void
    @State private var hover = false

    private var slug: String { "containers-group-\(ContainersListModel.slug(project.name))" }

    var body: some View {
        let showsActions = true
        HStack(spacing: CastleSpace.s) {
            Button { send(.groupToggled(project.name)) } label: {
                Image(systemName: "chevron.right").font(.system(size: CastleScale.caption, weight: .semibold))
                    .foregroundStyle(p.text3)
                    .rotationEffect(.degrees(open ? 90 : 0))
                    .frame(width: 16, height: 26)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(open ? "Fold \(project.name)" : "Unfold \(project.name)")
            .accessibilityValue(open ? "Open" : "Folded")
            .accessibilityIdentifier("\(slug)-toggle")

            Button { send(.selected(.group(project.name))) } label: {
                HStack(spacing: CastleSpace.s) {
                    RowTile(symbol: "square.stack.3d.up", selected: selected)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(project.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
                        Text(ContainersListModel.groupSubtitle(project)).font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1)
                    }
                    Spacer(minLength: CastleSpace.xs)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(project.name), Compose project, \(ContainersListModel.groupSubtitle(project))")
            .accessibilityAddTraits(selected ? [.isSelected] : [])
            .accessibilityIdentifier(slug)

            if showsActions {
                if project.runningCount < project.containers.count {
                    RowActionButton(title: "Start All", symbol: "play.fill", id: "\(slug)-start", selected: selected) { send(.groupAction(project.name, .start)) }
                }
                if project.runningCount > 0 {
                    RowActionButton(title: "Stop All", symbol: "stop.fill", id: "\(slug)-stop", selected: selected) { send(.groupAction(project.name, .stop)) }
                }
                RowActionButton(title: "Delete Group", symbol: "trash", id: "\(slug)-delete", selected: selected, destructive: true) { send(.deleteTapped(.group(project.name))) }
            }
            Group {
                StatusDot(project.runningCount > 0 ? .green : .gray)
            }
            .accessibilityHidden(true)
        }
        .modifier(RowChrome(selected: selected, hovered: hover || forceHover))
        .onHover { hover = $0 }
        .contextMenu {
            Button("Start All") { send(.groupAction(project.name, .start)) }.disabled(project.runningCount == project.containers.count)
            Button("Stop All") { send(.groupAction(project.name, .stop)) }.disabled(project.runningCount == 0)
            Button("Restart All") { send(.groupAction(project.name, .restart)) }
            Divider()
            Button("Delete Group…", role: .destructive) { send(.deleteTapped(.group(project.name))) }
        }
    }
}
