import SwiftUI

// One row of an outline list (a project with its members, or a loose item) drawn on the reference app's numbers:
// 48 pt pitch with no gap, the disclosure arrow in its own gutter, a coloured icon per item, the state dot on the icon,
// a 15 pt name over a 13 pt secondary line, an optional trailing count ("3/4"), and fixed action slots on the right
// (24 pt apart, the last one 16 pt from the list's edge), so a button never moves when another appears.

/// The numbers of an outline row, measured from the reference list (352 pt wide, 10 pt inset).
public enum OutlineRowMetrics {
    /// Row pitch: one row is 48 high and rows touch (spacing 0).
    public static let pitch: CGFloat = 48
    /// The selection rectangle is inset this far from the list's edges (cell x = 10 … width − 10).
    public static let inset: CGFloat = 10
    /// Corner of the selection rectangle.
    public static let selectionRadius: CGFloat = 10
    /// Centre of the disclosure arrow, from the cell's leading edge (the reference's triangle: list x 11, 15 wide, centre 18.5).
    public static let disclosureCentre: CGFloat = 8.5
    /// Width of the disclosure gutter.
    public static let disclosureWidth: CGFloat = 15
    /// Leading x of a level-0 icon, from the cell's leading edge (the reference's project stack at list x = 29).
    public static let iconX: CGFloat = 19
    /// A level-1 icon sits this far right of its parent's icon (the reference: 13 pt).
    public static let childIndent: CGFloat = 13
    /// Icon frames: a project stack and an item tile both 28 pt (the reference: 28 x 27 and 28 x 28).
    public static let projectIcon: CGFloat = 28
    public static let itemIcon: CGFloat = 28
    /// Space between the icon and the name (the reference: project name at list x 65, member name at 78).
    public static let iconGap: CGFloat = 8
    /// Action slot: 24 pt square, slots touch, so centres are 24 apart.
    public static let slot: CGFloat = 24
    /// The last slot ends this far from the cell's trailing edge (10 + 6 = 16 from the list's edge): slot centres at list x 276, 300, 324,
    /// the reference's Link, Stop and Trash.
    public static let trailingPadding: CGFloat = 6
    /// State dot on the icon's bottom-right corner, with a ring in the row's colour.
    public static let dot: CGFloat = 8
    public static let dotRing: CGFloat = 1.5
    /// Type: name 15 regular, secondary line and count 13.
    public static let titleSize: CGFloat = 15
    public static let subtitleSize: CGFloat = 13

    /// The icon's leading x inside the cell for a level.
    public static func iconLeading(level: Int) -> CGFloat { iconX + CGFloat(max(level, 0)) * childIndent }

    /// The centre x of slot `index` (0 = the rightmost) in a cell `width` wide.
    public static func slotCentre(_ index: Int, cellWidth width: CGFloat) -> CGFloat {
        width - trailingPadding - slot / 2 - CGFloat(index) * slot
    }
}

/// The colours the icons are drawn in: a fixed set, picked by a stable hash of a name, so a project keeps its colour across launches.
public enum OutlineHue: Int, CaseIterable, Sendable {
    case blue, purple, pink, orange, teal, green, indigo, red, yellow, mint

    public var color: Color {
        switch self {
        case .blue: Color(.sRGB, red: 0.20, green: 0.49, blue: 0.96)
        case .purple: Color(.sRGB, red: 0.62, green: 0.36, blue: 0.86)
        case .pink: Color(.sRGB, red: 0.93, green: 0.33, blue: 0.56)
        case .orange: Color(.sRGB, red: 0.96, green: 0.56, blue: 0.18)
        case .teal: Color(.sRGB, red: 0.15, green: 0.66, blue: 0.74)
        case .green: Color(.sRGB, red: 0.27, green: 0.70, blue: 0.36)
        case .indigo: Color(.sRGB, red: 0.37, green: 0.38, blue: 0.86)
        case .red: Color(.sRGB, red: 0.90, green: 0.30, blue: 0.27)
        case .yellow: Color(.sRGB, red: 0.88, green: 0.68, blue: 0.10)
        case .mint: Color(.sRGB, red: 0.20, green: 0.74, blue: 0.62)
        }
    }

    /// FNV-1a over the name's bytes (Swift's `Hasher` changes per launch).
    public static func of(_ name: String) -> OutlineHue {
        allCases[Int(fnv(name) % UInt64(allCases.count))]
    }

    /// The colours of Compose project stacks: seven hues far apart (the reference app draws each project in its own colour, so two
    /// projects side by side rarely share one; ten hues with purple next to indigo made blog, metrics and shop look alike).
    public static let projectHues: [OutlineHue] = [.blue, .purple, .pink, .orange, .green, .yellow, .teal]

    /// A project's colour from its name, stable across launches.
    public static func project(_ name: String) -> OutlineHue {
        projectHues[Int(fnv(name) % UInt64(projectHues.count))]
    }

    private static func fnv(_ name: String) -> UInt64 {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in name.utf8 { hash = (hash ^ UInt64(byte)) &* 0x100_0000_01b3 }
        return hash
    }
}

/// The icon of a row.
public enum OutlineIcon: Equatable, Sendable {
    /// A Compose project: a filled stack glyph in the project's colour.
    case projectStack(OutlineHue)
    /// An item: a filled tile in a colour with a white glyph.
    case symbol(String, OutlineHue)

    var size: CGFloat {
        switch self {
        case .projectStack: OutlineRowMetrics.projectIcon
        case .symbol: OutlineRowMetrics.itemIcon
        }
    }
}

/// A button in one of the fixed slots of a row.
public struct OutlineRowAction: Identifiable {
    /// 0 is the rightmost slot.
    public var slot: Int
    public var symbol: String
    public var help: String
    public var id: String
    public var isEnabled: Bool
    public var action: () -> Void

    public init(slot: Int, symbol: String, help: String, id: String, isEnabled: Bool = true, action: @escaping () -> Void) {
        self.slot = slot
        self.symbol = symbol
        self.help = help
        self.id = id
        self.isEnabled = isEnabled
        self.action = action
    }
}

/// The disclosure arrow of a row that has children.
public struct OutlineDisclosure {
    public var isOpen: Bool
    public var id: String
    public var label: String
    public var toggle: () -> Void

    public init(isOpen: Bool, id: String, label: String, toggle: @escaping () -> Void) {
        self.isOpen = isOpen
        self.id = id
        self.label = label
        self.toggle = toggle
    }
}

/// One outline row. The caller gives plain values and closures; the row draws the reference look and keeps every number in `OutlineRowMetrics`.
public struct OutlineRow: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    let level: Int
    let disclosure: OutlineDisclosure?
    let icon: OutlineIcon
    let stateDot: Tone?
    let title: String
    let subtitle: String?
    let trailing: String?
    let trailingID: String?
    let slotCount: Int
    let actions: [OutlineRowAction]
    let busy: Bool
    let selected: Bool
    let hovered: Bool
    let id: String
    let accessibilityLabel: String
    let help: String?
    let onSelect: () -> Void
    let menu: AnyView?
    @State private var hover = false

    public init(level: Int = 0, disclosure: OutlineDisclosure? = nil, icon: OutlineIcon, stateDot: Tone? = nil, title: String, subtitle: String? = nil,
                trailing: String? = nil, trailingID: String? = nil, slotCount: Int = 2, actions: [OutlineRowAction] = [], busy: Bool = false,
                selected: Bool = false, hovered: Bool = false, id: String, accessibilityLabel: String? = nil, help: String? = nil, menu: AnyView? = nil, onSelect: @escaping () -> Void) {
        self.level = level
        self.disclosure = disclosure
        self.icon = icon
        self.stateDot = stateDot
        self.title = title
        self.subtitle = subtitle
        self.trailing = trailing
        self.trailingID = trailingID
        self.slotCount = slotCount
        self.actions = actions
        self.busy = busy
        self.selected = selected
        self.hovered = hovered
        self.id = id
        self.accessibilityLabel = accessibilityLabel ?? title
        self.help = help
        self.onSelect = onSelect
        self.menu = menu
    }

    public var body: some View {
        HStack(spacing: 0) {
            disclosureGutter
            // Outside the button, so the row element's x is the icon's x (the smoke measures the 13 pt indent on it).
            Color.clear.frame(width: OutlineRowMetrics.iconLeading(level: level) - OutlineRowMetrics.disclosureCentre - OutlineRowMetrics.disclosureWidth / 2)
            ZStack(alignment: .leading) {
            Button(action: onSelect) {
                HStack(spacing: 0) {
                    iconView
                    Color.clear.frame(width: OutlineRowMetrics.iconGap + (OutlineRowMetrics.itemIcon - icon.size))
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title).font(.system(size: OutlineRowMetrics.titleSize)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
                        if let subtitle {
                            Text(subtitle).font(.system(size: OutlineRowMetrics.subtitleSize)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
                        }
                    }
                    Spacer(minLength: 4)
                }
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(help ?? title)
            // The button itself is the row's element: AXPress selects (as VoiceOver's press does), and its right-click menu is on the
            // same element, so AXShowMenu opens it.
            .accessibilityLabel(accessibilityLabel)
            .accessibilityValue(trailing ?? "")
            .accessibilityAddTraits(selected ? [.isSelected] : [])
            .accessibilityIdentifier(id)
            .modifier(OptionalContextMenu(menu: menu))
                // The icon's own element (the row button merges its children): its frame can be measured (`<id>-icon`).
                Color.clear.frame(width: icon.size, height: icon.size)
                    .allowsHitTesting(false)
                    .accessibilityElement()
                    .accessibilityLabel(iconLabel)
                    .accessibilityAddTraits(.isImage)
                    .accessibilityIdentifier("\(id)-icon")
            }
            if busy {
                Group {
                    // ProgressView does not draw in an offscreen render.
                    if isStatic { Image(systemName: "ellipsis").font(.system(size: OutlineRowMetrics.subtitleSize, weight: .semibold)).foregroundStyle(p.text2) }
                    else { ProgressView().controlSize(.small) }
                }
                .padding(.trailing, 6)
                .accessibilityLabel("Busy")
            }
            if let trailing {
                Text(trailing).font(.system(size: OutlineRowMetrics.subtitleSize)).monospacedDigit().foregroundStyle(p.text2)
                    .padding(.trailing, 6)
                    .accessibilityIdentifier(trailingID ?? "\(id)-count")
            }
            slots
            Color.clear.frame(width: OutlineRowMetrics.trailingPadding)
        }
        .frame(height: OutlineRowMetrics.pitch)
        .contentShape(Rectangle())
        .onTapGesture(perform: onSelect)
        .background(RoundedRectangle(cornerRadius: OutlineRowMetrics.selectionRadius, style: .continuous)
            .fill(selected ? p.listSelected : (hover || hovered) ? p.rowHover : .clear))
        .onHover { hover = $0 }
        .modifier(OptionalContextMenu(menu: menu))
    }

    private var iconLabel: String {
        switch icon {
        case .projectStack: "Compose project icon"
        case .symbol: "Container icon"
        }
    }

    @ViewBuilder private var disclosureGutter: some View {
        let leading = OutlineRowMetrics.disclosureCentre - OutlineRowMetrics.disclosureWidth / 2
        Color.clear.frame(width: leading)
        if let disclosure {
            Button(action: disclosure.toggle) {
                Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(p.text2)
                    .rotationEffect(.degrees(disclosure.isOpen ? 90 : 0))
                    .frame(width: OutlineRowMetrics.disclosureWidth, height: OutlineRowMetrics.pitch)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(disclosure.label)
            .accessibilityValue(disclosure.isOpen ? "Open" : "Folded")
            .accessibilityIdentifier(disclosure.id)
        } else {
            Color.clear.frame(width: OutlineRowMetrics.disclosureWidth)
        }
    }

    private var iconView: some View {
        ZStack(alignment: .bottomTrailing) {
            switch icon {
            case .projectStack(let hue):
                Image(systemName: "square.stack.3d.up.fill").font(.system(size: 19, weight: .regular))
                    .symbolRenderingMode(.hierarchical).foregroundStyle(hue.color)
                    .frame(width: OutlineRowMetrics.projectIcon, height: OutlineRowMetrics.projectIcon)
            case .symbol(let symbol, let hue):
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(LinearGradient(colors: [hue.color.opacity(0.85), hue.color], startPoint: .top, endPoint: .bottom))
                    .frame(width: OutlineRowMetrics.itemIcon, height: OutlineRowMetrics.itemIcon)
                    .overlay { Image(systemName: symbol).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white) }
            }
            if let stateDot {
                Circle().fill(p.color(stateDot))
                    .frame(width: OutlineRowMetrics.dot, height: OutlineRowMetrics.dot)
                    .padding(OutlineRowMetrics.dotRing)
                    .background(Circle().fill(selected ? p.listSelected : p.page))
                    .offset(x: 3, y: 3)
                    .accessibilityHidden(true)
            }
        }
        .frame(width: icon.size, height: icon.size)
        .accessibilityHidden(true)
    }

    private var slots: some View {
        HStack(spacing: 0) {
            ForEach((0..<max(slotCount, 0)).reversed(), id: \.self) { index in
                if let action = actions.first(where: { $0.slot == index }) {
                    Button(action: action.action) {
                        Image(systemName: action.symbol).font(.system(size: 12, weight: .medium))
                            .foregroundStyle(p.text2)
                            .frame(width: OutlineRowMetrics.slot, height: OutlineRowMetrics.slot)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(!action.isEnabled)
                    .opacity(action.isEnabled ? 1 : 0.4)
                    .help(action.help)
                    .accessibilityLabel(action.help)
                    .accessibilityIdentifier(action.id)
                } else {
                    Color.clear.frame(width: OutlineRowMetrics.slot, height: OutlineRowMetrics.slot).accessibilityHidden(true)
                }
            }
        }
    }
}

/// A right-click menu when one is given.
private struct OptionalContextMenu: ViewModifier {
    let menu: AnyView?
    func body(content: Content) -> some View {
        if let menu { content.contextMenu { menu } } else { content }
    }
}
