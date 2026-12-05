import SwiftUI

// MARK: Sidebar

/// The count on a sidebar row (what needs the person): a red capsule with white digits. The row says it in its hint; the badge itself is no control and no text item of its own.
public struct SidebarBadge: View {
    let count: Int
    public init(count: Int) { self.count = count }
    public var body: some View {
        Text("\(count)")
            .font(.castle(.caption, .semibold)).monospacedDigit()
            .foregroundStyle(.white)
            .padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
            .background(Capsule().fill(Color.hex(0xd93025)))
            .accessibilityHidden(true)
    }
}

/// One row of the sidebar: a symbol in the accent, a title, an optional count badge. Selected rows take the accent fill with white text; a row under the pointer takes the light hover fill.
/// `hovered` draws the hover look without a pointer (the gallery).
public struct SidebarRow: View {
    @Environment(\.palette) private var p
    @Environment(\.isEnabled) private var enabled
    let title: String
    let symbol: String
    let badge: Int
    let selected: Bool
    let forceHover: Bool
    let action: () -> Void
    @State private var hover = false

    public init(_ title: String, symbol: String, badge: Int = 0, selected: Bool = false, hovered: Bool = false, action: @escaping () -> Void = {}) {
        self.title = title; self.symbol = symbol; self.badge = badge; self.selected = selected; self.forceHover = hovered; self.action = action
    }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: symbol).font(.system(size: CastleScale.callout, weight: .regular)).frame(width: 20)
                    .foregroundStyle(selected ? Color.white : p.accent)
                Text(title).font(.castle(.body, .medium)).foregroundStyle(selected ? Color.white : p.text).lineLimit(1)
                    .minimumScaleFactor(0.9).allowsTightening(true)      // "Activity Monitor" fits the 168 sidebar
                Spacer(minLength: CastleSpace.xs)
                if badge > 0 { SidebarBadge(count: badge) }
            }
            .padding(.horizontal, CastleSpace.s).frame(minHeight: 30)
            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(selected ? p.accentFill : (hover || forceHover) ? p.rowHover : .clear))
            .overlay { if selected { RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).strokeBorder(p.rowSelectedOutline, lineWidth: 2) } }
            .opacity(enabled ? 1 : 0.45)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityHint(badge > 0 ? "\(badge) to answer" : "")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// The sidebar's own hide toggle: a round glass button at the sidebar's edge. In the live window it is the system's glass; where nothing can draw glass it is the palette's glass fill.
public struct HideSidebarButton: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    let action: () -> Void
    public init(action: @escaping () -> Void = {}) { self.action = action }
    public var body: some View {
        let icon = Image(systemName: "sidebar.leading").font(.system(size: CastleScale.body, weight: .regular)).frame(width: 16, height: 16)
        Group {
            if isStatic || p.glassOpaque {
                Button(action: action) { icon.frame(width: 32, height: 32).background(Circle().fill(p.glass)).overlay(Circle().strokeBorder(p.glassRim, lineWidth: p.glassRimWidth)) }
                    .buttonStyle(.plain)
            } else {
                Button(action: action) { icon }.buttonStyle(.glass).buttonBorderShape(.circle).controlSize(.regular)
            }
        }
        .help("Hide Sidebar")
        .accessibilityLabel("Hide Sidebar")
    }
}

// MARK: Lists

/// A section header of a list: a small label in the secondary colour with a count and, when `onToggle` is given, a fold toggle.
public struct SectionHeader: View {
    @Environment(\.palette) private var p
    let title: String
    let count: Int?
    let open: Bool
    let onToggle: (() -> Void)?
    public init(_ title: String, count: Int? = nil, open: Bool = true, onToggle: (() -> Void)? = nil) { self.title = title; self.count = count; self.open = open; self.onToggle = onToggle }
    public var body: some View {
        let label = HStack(spacing: CastleSpace.xs + 2) {
            Text(title)
            if let count { Text("\(count)").foregroundStyle(p.text3) }
            Spacer(minLength: 0)
            if onToggle != nil { Image(systemName: "chevron.right").font(.system(size: 9, weight: .semibold)).foregroundStyle(p.text3).rotationEffect(.degrees(open ? 90 : 0)) }
        }
        .font(.castle(.caption, .semibold)).foregroundStyle(p.text2)
        .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.m).padding(.bottom, CastleSpace.xs)
        if let onToggle {
            Button(action: onToggle) { label.contentShape(Rectangle()) }.buttonStyle(.plain).accessibilityValue(open ? "Open" : "Folded")
        } else {
            label.accessibilityAddTraits(.isHeader)
        }
    }
}

/// One row of a list (containers, images, volumes, machines), 48 high: a leading symbol tile, a name (truncated in the middle unless asked
/// otherwise), one line under it and a trailing view (a status mark, or a button that shows on hover).
/// A selected row takes the grey contract fill (the same as the Containers list, `Palette.listSelected`) with the ink unchanged; a row under the pointer takes the light hover fill. `hovered` draws the hover look without a pointer (the gallery).
public struct ListRow<Trailing: View>: View {
    @Environment(\.palette) private var p
    @Environment(\.isEnabled) private var enabled
    let title: String
    let subtitle: String?
    let symbol: String
    let selected: Bool
    let warns: Bool
    let forceHover: Bool
    let middleTruncation: Bool
    let trailing: Trailing
    let action: () -> Void
    @State private var hover = false

    public init(_ title: String, subtitle: String? = nil, symbol: String, selected: Bool = false, warns: Bool = false, hovered: Bool = false, middleTruncation: Bool = true,
                @ViewBuilder trailing: () -> Trailing = { EmptyView() }, action: @escaping () -> Void = {}) {
        self.title = title; self.subtitle = subtitle; self.symbol = symbol; self.selected = selected; self.warns = warns; self.forceHover = hovered; self.middleTruncation = middleTruncation; self.action = action; self.trailing = trailing()
    }

    public var body: some View {
        let on = selected
        Button(action: action) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: symbol).font(.system(size: CastleScale.callout)).foregroundStyle(p.text2)
                    .frame(width: 34, height: 34).background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(on ? p.text.opacity(0.08) : p.fill))
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.castle(.body, .medium)).foregroundStyle(p.text).lineLimit(1).truncationMode(middleTruncation ? .middle : .tail)
                    if let subtitle {
                        Text(subtitle).font(.castle(.caption)).foregroundStyle(warns ? p.orangeInk : p.text2).lineLimit(1).truncationMode(.tail)
                    }
                }
                Spacer(minLength: CastleSpace.xs)
                trailing
            }
            .padding(.vertical, 6).padding(.leading, CastleSpace.s).padding(.trailing, CastleSpace.s)
            .frame(minHeight: 48)      // the contract row height (48)
            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(on ? p.listSelected : (hover || forceHover) ? p.rowHover : .clear))
            .overlay { if on { RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).strokeBorder(p.rowSelectedOutline, lineWidth: 2) } }
            .opacity(enabled ? 1 : 0.45)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(on ? [.isSelected, .isButton] : .isButton)
    }
}

// MARK: Tabs

/// The segmented tab bar of a detail page (Info, Stats, Logs, Terminal, Files): a capsule track with the chosen tab raised. A tab may carry a symbol. `hovered` draws the hover look on one tab without a pointer.
public struct CastleTabBar: View {
    @Environment(\.palette) private var p
    @Environment(\.isEnabled) private var enabled
    public struct Tab: Equatable, Sendable {
        public var title: String
        public var symbol: String?
        /// The tab's accessibility id (a smoke flow presses it); nil for none.
        public var id: String?
        public init(_ title: String, symbol: String? = nil, id: String? = nil) { self.title = title; self.symbol = symbol; self.id = id }
    }
    let tabs: [Tab]
    let selection: Int
    let hovered: Int?
    let onSelect: (Int) -> Void
    @State private var hover: Int?

    public init(_ tabs: [Tab], selection: Int, hovered: Int? = nil, onSelect: @escaping (Int) -> Void = { _ in }) { self.tabs = tabs; self.selection = selection; self.hovered = hovered; self.onSelect = onSelect }

    public var body: some View {
        HStack(spacing: 1) {
            ForEach(tabs.indices, id: \.self) { index in
                let chosen = index == selection
                let hot = (hover ?? hovered) == index && !chosen
                Button { onSelect(index) } label: {
                    HStack(spacing: CastleSpace.xs) {
                        if let symbol = tabs[index].symbol { Image(systemName: symbol).font(.system(size: CastleScale.caption, weight: .medium)) }
                        Text(tabs[index].title).font(.castle(.body, .medium))
                    }
                    .foregroundStyle(chosen ? p.text : p.text2)
                    .padding(.horizontal, CastleSpace.m).frame(minHeight: 26)
                    .background {
                        if chosen { Capsule().fill(p.segmentChosen).shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5) }
                        else if hot { Capsule().fill(p.hover) }
                    }
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain).focusEffectDisabled()
                .onHover { hover = $0 ? index : (hover == index ? nil : hover) }
                .accessibilityLabel(tabs[index].title).accessibilityAddTraits(chosen ? .isSelected : [])
                .accessibilityIdentifier(tabs[index].id ?? "")
            }
        }
        .padding(2)
        .background(Capsule().fill(p.fill))
        .opacity(enabled ? 1 : 0.45)
        .accessibilityElement(children: .contain)
    }
}
