import SwiftUI

// MARK: One toolbar row (OrbStack's layout)

/// The places of the one toolbar row of a list-and-detail page, measured on the reference app at 1280 x 800 (window coordinates):
/// the sidebar toggle ends at 132, the page title starts 20 into the list column (188: the reference's pictures at 1280 and 1040, owner
/// review 1; the earlier 4 put the title against the sidebar's edge), the list column's icon buttons end 4 before the
/// column's edge, the New button sits 5 into the detail column, the tabs are centred between the New button and the item's actions,
/// the last action ends 4 before the window's edge.
public enum PageToolbarMetrics {
    /// The height of the toolbar band (the window's title bar with its toolbar).
    public static let band: CGFloat = 52
    /// Where the sidebar toggle's toolbar item ends in the live window, and the inset the toolbar gives every item's content.
    public static let toggleEnd: CGFloat = 136
    /// The sidebar toggle's circle starts this far into its 44 pt item (AppKit puts the item at window x 92): 16 pt after the zoom button's
    /// right edge (76 + 4 = 80), OrbStack's gap measured on its pictures at 1280 x 800 and 1040 x 680 (owner's last notes T1).
    public static let toggleLead: CGFloat = 4
    public static let itemInset: CGFloat = 4
    /// The list column's width.
    public static let listWidth: CGFloat = 352
    /// The title's start inside the list column, from the sidebar's edge (OrbStack: 168 + 20 = 188 at 1280 x 800 and 1040 x 680).
    public static let titleInset: CGFloat = 20
    /// With the sidebar hidden, the title's start after the sidebar toggle's item.
    public static let titleAfterToggle: CGFloat = 12
    /// The least room between the title block's end and the list's buttons: with the sidebar hidden the row takes its natural width and
    /// the subtitle ended 6 pt before the first glass button; 8 more makes it 14, as the toggle's circle to the title.
    public static let titleToButtons: CGFloat = 8
    /// The list column's icon buttons end this far before the column's edge.
    public static let listButtonsInset: CGFloat = 4
    /// The side of an icon button (a glass circle) and its slot in the row.
    public static let button: CGFloat = 38
    public static let buttonSlot: CGFloat = 44
    /// A menu button (icon and chevron), as wide as the reference app's Sort & Filter.
    public static let menuSlot: CGFloat = 53
    /// The New button: its slot starts this far into the detail column.
    public static let newGap: CGFloat = 5
    public static let newSlot: CGFloat = 40
    /// A tab of the segmented control and its height.
    public static let segment: CGFloat = 73
    public static let segmentHeight: CGFloat = 36
    /// Where the page title starts in the window: 20 past the sidebar's edge (the page starts after its 1 pt hairline), or 12 after the
    /// sidebar toggle's item when the sidebar is hidden (`pageX` 0).
    public static func titleX(pageX: CGFloat) -> CGFloat {
        let column = max(0, pageX - 1)
        return column >= toggleEnd ? column + titleInset : toggleEnd + titleAfterToggle
    }
    /// The space between the last action and the window's edge.
    public static let trailingInset: CGFloat = 0
}

/// What the shell lends to the toolbar of every page it shows: the machine picker (with the docker chip after it) for the page's subtitle,
/// the Open in New Window button for the item actions, and where the page starts in the window (the sidebar's width, 0 when it is hidden).
public struct ShellToolbarParts {
    /// "default ▾" and, when docker commands go elsewhere, the quiet chip; nil on a page that does not follow a machine.
    public var machine: AnyView?
    /// Open in New Window (the shell owns the window); nil where there is none.
    public var openInNewWindow: AnyView?
    /// Where the page's first column starts in the window.
    public var pageX: CGFloat

    public init(machine: AnyView? = nil, openInNewWindow: AnyView? = nil, pageX: CGFloat = 169) {
        self.machine = machine; self.openInNewWindow = openInNewWindow; self.pageX = pageX
    }
}

private struct ShellToolbarKey: EnvironmentKey { static var defaultValue: ShellToolbarParts { ShellToolbarParts() } }
extension EnvironmentValues {
    /// The shell's parts of the page toolbar (`ShellToolbarParts`).
    public var shellToolbar: ShellToolbarParts {
        get { self[ShellToolbarKey.self] }
        set { self[ShellToolbarKey.self] = newValue }
    }
}

/// The tabs of the selected item, drawn as one segmented control centred over the detail column.
public struct ToolbarTabs {
    public var tabs: [CastleTabBar.Tab]
    public var selection: Int
    /// The control's id (`<resource>-tabs`); each tab keeps its own id (`<resource>-tab-<name>`).
    public var id: String
    public var onSelect: (Int) -> Void
    public init(_ tabs: [CastleTabBar.Tab], selection: Int, id: String, onSelect: @escaping (Int) -> Void) {
        self.tabs = tabs; self.selection = selection; self.id = id; self.onSelect = onSelect
    }
}

extension View {
    /// The page's one toolbar row (OrbStack's): over the list column the title, a subtitle that starts with the shell's machine picker, and the
    /// list's icon buttons; over the detail column the New button, the item's tabs as one centred segmented control, and the item's actions as
    /// icon buttons at the trailing end (then Open in New Window). Live it fills the window's toolbar; an offscreen render draws the same band
    /// above the page. Ids: `<resource>-title`, `<subtitleID>` (the subtitle's words), the tabs' and buttons' own.
    public func pageToolbar<ListButtons: View, New: View, Actions: View>(
        _ title: String, subtitle: String?, resource: String, subtitleID: String? = nil, tabs: ToolbarTabs? = nil, newItemWindow: Bool = true,
        @ViewBuilder listButtons: () -> ListButtons = { EmptyView() }, @ViewBuilder new: () -> New = { EmptyView() },
        @ViewBuilder actions: () -> Actions = { EmptyView() }
    ) -> some View {
        modifier(PageToolbarModifier(title: title, subtitle: subtitle, resource: resource, subtitleID: subtitleID, tabs: tabs, newItemWindow: newItemWindow,
                                     listButtons: listButtons(), new: new(), actions: actions()))
    }
}

struct PageToolbarModifier<ListButtons: View, New: View, Actions: View>: ViewModifier {
    let title: String
    let subtitle: String?
    let resource: String
    let subtitleID: String?
    let tabs: ToolbarTabs?
    let newItemWindow: Bool
    let listButtons: ListButtons
    let new: New
    let actions: Actions
    @Environment(\.isStaticRender) private var isStatic
    @Environment(\.detailWindow) private var detailWindow
    @Environment(\.shellToolbar) private var shell
    @Environment(\.palette) private var p
    @State private var pageWidth: CGFloat = 0
    /// Where AppKit really put the navigation item (window x). It differs between macOS releases (4 pt between 27.0 and 27.2), so the
    /// title's place is measured, never assumed (owner review 1).
    @State private var itemStart: CGFloat?

    private typealias M = PageToolbarMetrics

    /// The tabs fold into one popup (OrbStack's "Logs ⇕") when the segments, the New button and up to three actions do not fit over the
    /// detail column.
    private var compactTabs: Bool {
        guard let tabs, pageWidth > 0 else { return false }
        let detail = detailWindow ? pageWidth : pageWidth - M.listWidth
        return detail < CGFloat(tabs.tabs.count) * M.segment + M.newGap + M.newSlot + 3 * M.buttonSlot + 2 * CastleSpace.l
    }

    func body(content: Content) -> some View {
        if isStatic {
            VStack(spacing: 0) {
                staticBand
                content.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { pageWidth = $0 }
        } else {
            content
                // An element of its own beside the page's content: a page container with one child would hand its id to that child
                // (the toolbar row took the title row out of the page, which was the other child).
                .overlay(alignment: .topLeading) {
                    Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel(title)
                        .accessibilityIdentifier("\(resource)-toolbar-anchor")
                }
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { pageWidth = $0 }
                .toolbar { live }
        }
    }

    // MARK: Live (the window's toolbar)

    @ToolbarContentBuilder private var live: some ToolbarContent {
        if !detailWindow {
            // A container per item (EV2-07): without it AppKit gives every button of the item the item's first label ("Volumes", "Open").
            ToolbarItem(placement: .navigation) {
                cluster(start: itemStart ?? M.toggleEnd + M.itemInset)
                    .background(alignment: .leading) { WindowXProbe { x in if itemStart != x { itemStart = x } } }
                    .accessibilityElement(children: .contain)
            }
                .sharedBackgroundVisibility(.hidden)
        }
        ToolbarSpacer(.flexible)
        if let tabs {
            ToolbarItem(placement: .automatic) { ToolbarSegments(tabs: tabs, compact: compactTabs) }
                .sharedBackgroundVisibility(.hidden)
        }
        ToolbarSpacer(.flexible)
        ToolbarItem(placement: .automatic) { trailing.accessibilityElement(children: .contain) }
            .sharedBackgroundVisibility(.hidden)
    }

    /// From `start` (window x) to the New button's end: the title block, the list's buttons (ending 4 before the list column's edge), the New button.
    private func cluster(start: CGFloat) -> some View {
        let listStart = shell.pageX
        // The page starts after the sidebar's hairline; the list column's edges are measured from the sidebar's edge (as the reference's).
        let column = max(0, listStart - 1)
        let titleX = M.titleX(pageX: listStart)
        let listEnd = column + PageToolbarMetrics.listWidth
        let width = max(0, listEnd + M.newGap + M.newSlot - start)
        let row = HStack(spacing: 0) {
            Color.clear.frame(width: max(0, titleX - start), height: 1)
            titleBlock.frame(maxWidth: .infinity, alignment: .leading)
            Color.clear.frame(width: M.titleToButtons, height: 1)
            HStack(spacing: 0) { listButtons }
            Color.clear.frame(width: M.listButtonsInset + M.newGap, height: 1)
            HStack(spacing: 0) { new }.frame(width: M.newSlot, alignment: .center)
        }
        // With the sidebar hidden the title starts after the toggle, so the room before the list column's edge is short: the row takes its
        // natural width from the leading edge (an item narrower than its content centres the overflow and pulled the title 16 pt back
        // under the toggle, owner review 1). With the sidebar shown the row keeps the column's width and the subtitle's end is cut.
        return Group {
            if column < M.toggleEnd {
                row.frame(minWidth: width, alignment: .leading).fixedSize(horizontal: true, vertical: false).frame(height: M.band)
            } else {
                row.frame(width: width, height: M.band)
            }
        }
    }

    private var titleBlock: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1)
                .accessibilityAddTraits(.isHeader).accessibilityIdentifier("\(resource)-title")
            // Where the room is short (the Kubernetes pages' three buttons), the count gives way before the machine and its docker chip are
            // cut: the full words, then the number alone, then no count; the element keeps the full words (owner review, real Colima run).
            ViewThatFits(in: .horizontal) {
                subtitleRow(subtitle)
                if let short = Self.shortSubtitle(subtitle) { subtitleRow(short) }
                subtitleRow(nil)
            }
            .font(.castle(.caption))
        }
        // The block as one element (`<resource>-title-block`), so a flow measures its centre against the round buttons (owner review 1).
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("\(resource)-title-block")
    }

    private func subtitleRow(_ shown: String?) -> some View {
        HStack(spacing: CastleSpace.xs) {
            if let machine = shell.machine {
                machine.fixedSize()
                if shown != nil { Text("·").foregroundStyle(p.text3).accessibilityHidden(true) }
            }
            if let shown, let subtitle {
                Text(shown).foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail)
                    .accessibilityLabel(subtitle).accessibilityValue(subtitle)
                    .optionalAccessibilityID(subtitleID ?? "\(resource)-toolbar-subtitle")
            } else if let subtitle, shell.machine != nil {
                // No room for the count: it stays readable by VoiceOver and the flows.
                Color.clear.frame(width: 0, height: 0).accessibilityElement().accessibilityLabel(subtitle).accessibilityValue(subtitle)
                    .optionalAccessibilityID(subtitleID ?? "\(resource)-toolbar-subtitle")
            } else if let subtitle {
                Text(subtitle).foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail)
                    .accessibilityLabel(subtitle).accessibilityValue(subtitle)
                    .optionalAccessibilityID(subtitleID ?? "\(resource)-toolbar-subtitle")
            }
        }
    }

    /// "3 in all namespaces" → "3", "14 running" → "14": the count's number when the words do not fit.
    static func shortSubtitle(_ subtitle: String?) -> String? {
        guard let subtitle, let first = subtitle.split(separator: " ").first, Int(first) != nil, String(first) != subtitle else { return nil }
        return String(first)
    }

    private var trailing: some View {
        HStack(spacing: 0) {
            actions
            if newItemWindow, let open = shell.openInNewWindow { open }
        }
        .padding(.trailing, M.trailingInset)
    }

    // MARK: Static (an offscreen render)

    private var staticBand: some View {
        HStack(spacing: 0) {
            if !detailWindow { cluster(start: max(0, shell.pageX - 1)).padding(.leading, shell.pageX > 0 ? -1 : 0) }
            Spacer(minLength: CastleSpace.s)
            if let tabs { ToolbarSegments(tabs: tabs, compact: compactTabs) }
            Spacer(minLength: CastleSpace.s)
            trailing
        }
        .frame(height: M.band)
        .frame(maxWidth: .infinity)
        // The hairline the live window draws under its toolbar row (over the page's columns).
        .overlay(alignment: .bottom) { Rectangle().fill(p.sep).frame(height: 1).offset(y: 1) }
    }
}

// MARK: Pieces

/// The tabs as one segmented control (OrbStack's: 73 x 36 segments in a glass capsule), each tab a button with its own id.
public struct ToolbarSegments: View {
    let tabs: ToolbarTabs
    /// A narrow detail column: one popup with the chosen tab's name (OrbStack's "Logs ⇕"); each tab keeps its id as a menu item.
    var compact = false
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @State private var hover: Int?

    public init(tabs: ToolbarTabs, compact: Bool = false) { self.tabs = tabs; self.compact = compact }

    public var body: some View {
        if compact { popup } else { segments }
    }

    private var popup: some View {
        let title = tabs.tabs.indices.contains(tabs.selection) ? tabs.tabs[tabs.selection].title : ""
        let label = HStack(spacing: CastleSpace.s) {
            Text(title).font(.castle(.body, .medium)).foregroundStyle(p.text)
            Image(systemName: "chevron.up.chevron.down").font(.system(size: 10, weight: .semibold)).foregroundStyle(p.text2)
        }
        .padding(.horizontal, CastleSpace.l).frame(minWidth: 2 * PageToolbarMetrics.segment, minHeight: PageToolbarMetrics.segmentHeight)
        return Group {
            if isStatic {
                label.background(Capsule().fill(p.card)).overlay(Capsule().strokeBorder(p.sep, lineWidth: 0.5))
            } else {
                Menu {
                    ForEach(tabs.tabs.indices, id: \.self) { index in
                        Button { tabs.onSelect(index) } label: {
                            if index == tabs.selection { Label(tabs.tabs[index].title, systemImage: "checkmark") } else { Text(tabs.tabs[index].title) }
                        }
                        .optionalAccessibilityID(tabs.tabs[index].id)
                    }
                } label: { label.contentShape(Capsule()) }
                    .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                    .glassEffect(.regular.interactive(), in: Capsule())
            }
        }
        .accessibilityLabel("Tab").accessibilityValue(title)
        .accessibilityIdentifier(tabs.id)
    }

    private var segments: some View {
        let row = HStack(spacing: 0) {
            ForEach(tabs.tabs.indices, id: \.self) { index in
                let chosen = index == tabs.selection
                Button { tabs.onSelect(index) } label: {
                    Text(tabs.tabs[index].title).font(.castle(.body, .medium)).foregroundStyle(chosen || hover == index ? p.text : p.text2)
                        .lineLimit(1)
                        .frame(minWidth: PageToolbarMetrics.segment, minHeight: PageToolbarMetrics.segmentHeight)
                        .padding(.horizontal, tabs.tabs[index].title.count > 9 ? CastleSpace.s : 0)
                        .background { if chosen { Capsule().fill(p.fill2) } }
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain).focusEffectDisabled()
                .onHover { hover = $0 ? index : (hover == index ? nil : hover) }
                .accessibilityLabel(tabs.tabs[index].title).accessibilityAddTraits(chosen ? .isSelected : [])
                .optionalAccessibilityID(tabs.tabs[index].id)
            }
        }
        .padding(1)
        return Group {
            if isStatic {
                row.background(Capsule().fill(p.card)).overlay(Capsule().strokeBorder(p.sep, lineWidth: 0.5))
            } else {
                row.glassEffect(.regular, in: Capsule())
            }
        }
        .fixedSize()
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(tabs.id)
    }
}

/// An icon button of the toolbar row: a 38 pt glass circle in a 44 pt slot (a menu: a 53 pt capsule with a chevron).
/// `slot: false` draws the circle alone (the sidebar toggle, which places itself after the window buttons): its frame is the circle.
public struct ToolbarIconButtonStyle: ButtonStyle {
    var menu: Bool
    var prominent: Bool
    var slot: Bool
    @Environment(\.isEnabled) private var enabled
    public init(menu: Bool = false, prominent: Bool = false, slot: Bool = true) { self.menu = menu; self.prominent = prominent; self.slot = slot }
    public func makeBody(configuration: Configuration) -> some View {
        ToolbarIconBody(label: configuration.label, pressed: configuration.isPressed, menu: menu, prominent: prominent, enabled: enabled, slot: slot)
    }
}

private struct ToolbarIconBody<Label: View>: View {
    let label: Label
    let pressed: Bool
    let menu: Bool
    let prominent: Bool
    let enabled: Bool
    var slot = true
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    private typealias M = PageToolbarMetrics

    var body: some View {
        if slot {
            circle.frame(width: menu ? M.menuSlot : M.buttonSlot, height: M.button + 6)
        } else {
            circle
        }
    }

    private var circle: some View {
        let shape = Capsule()
        let face = label
            .font(.system(size: 15, weight: .regular))
            .foregroundStyle(prominent ? p.accent : p.text)
            .frame(width: menu ? M.menuSlot - 6 : M.button, height: M.button)
            .contentShape(shape)
            .opacity(enabled ? (pressed ? 0.6 : 1) : 0.35)
        return Group {
            if isStatic {
                face.background(shape.fill(p.card)).overlay(shape.strokeBorder(p.sep, lineWidth: 0.5))
            } else {
                face.glassEffect(.regular.interactive(), in: shape)
            }
        }
    }
}

/// The label of a toolbar menu: its icon and a small chevron (OrbStack's Sort & Filter).
public struct ToolbarMenuLabel: View {
    let symbol: String
    public init(_ symbol: String) { self.symbol = symbol }
    public var body: some View {
        HStack(spacing: 3) {
            Image(systemName: symbol)
            Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold))
        }
    }
}

/// Reports its own leading edge in window coordinates (AppKit's, top-left origin is irrelevant for x) whenever it or a view above it moves: a toolbar item's
/// SwiftUI geometry is local to the item's hosting view, so only the NSView knows where the item sits in the window.
struct WindowXProbe: NSViewRepresentable {
    let report: (CGFloat) -> Void

    func makeNSView(context: Context) -> ProbeView { ProbeView(report: report) }
    func updateNSView(_ view: ProbeView, context: Context) { view.report = report; view.measure() }

    final class ProbeView: NSView {
        var report: (CGFloat) -> Void
        private var last: CGFloat?
        init(report: @escaping (CGFloat) -> Void) { self.report = report; super.init(frame: .zero) }
        required init?(coder: NSCoder) { nil }
        /// Frame-change observers on every view above this one: the toolbar places a new page's item view after the item is in the
        /// window (and moves it again after a resize), which moves this view in the window without calling anything on it.
        private var watched: [NSObjectProtocol] = []
        override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); watchAncestors(); measure() }
        override func viewDidMoveToSuperview() { super.viewDidMoveToSuperview(); watchAncestors(); measure() }
        override func layout() { super.layout(); measure() }
        override func setFrameOrigin(_ origin: NSPoint) { super.setFrameOrigin(origin); measure() }
        private func watchAncestors() {
            let center = NotificationCenter.default
            watched.forEach(center.removeObserver)
            watched = []
            guard window != nil else { return }
            var view = superview
            while let ancestor = view {
                ancestor.postsFrameChangedNotifications = true
                watched.append(center.addObserver(forName: NSView.frameDidChangeNotification, object: ancestor, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.measure() }
                })
                view = ancestor.superview
            }
        }
        func measure() {
            guard window != nil else { return }
            let x = (convert(bounds, to: nil).minX).rounded()
            guard x != last else { return }
            last = x
            let report = report
            DispatchQueue.main.async { report(x) }
        }
    }
}
