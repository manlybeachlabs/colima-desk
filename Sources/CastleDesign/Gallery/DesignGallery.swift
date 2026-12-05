import SwiftUI

/// One picture of the gallery: a name (a file name for the snapshot tool) and a view that shows one component in all of its states.
public struct GallerySurface: Identifiable, Sendable {
    public let id: String
    public let title: String
    public let make: @MainActor @Sendable () -> AnyView
    public init(id: String, title: String, make: @escaping @MainActor @Sendable () -> AnyView) { self.id = id; self.title = title; self.make = make }
}

/// Every component of the design system in every state (normal, hovered, pressed, selected, disabled), on one scrolling page. The snapshot tool renders `DesignGallery` whole, or one picture
/// per entry of `DesignGallery.surfaces`, in light and dark.
public struct DesignGallery: View {
    @Environment(\.palette) private var p
    public init() {}

    /// The pictures, one per component group, in the order of the page.
    public static let surfaces: [GallerySurface] = [
        GallerySurface(id: "buttons", title: "Buttons") { AnyView(GalleryButtons()) },
        GallerySurface(id: "sidebar", title: "Sidebar") { AnyView(GallerySidebar()) },
        GallerySurface(id: "list", title: "List") { AnyView(GalleryList()) },
        GallerySurface(id: "tabs", title: "Tabs") { AnyView(GalleryTabs()) },
        GallerySurface(id: "status", title: "Status and badges") { AnyView(GalleryStatus()) },
        GallerySurface(id: "forms", title: "Forms and groups") { AnyView(GalleryForms()) },
        GallerySurface(id: "form-rows", title: "Form rows") { AnyView(GalleryFormRows()) },
        GallerySurface(id: "dialogs", title: "Confirm dialogs") { AnyView(GalleryDialogs()) },
        GallerySurface(id: "screens", title: "Error and not-installed screens") { AnyView(GalleryScreens()) },
        GallerySurface(id: "windows", title: "About window and Licences sheet") { AnyView(GalleryWindows()) },
        GallerySurface(id: "page", title: "Page frame, empty state and toast") { AnyView(GalleryPage()) },
        GallerySurface(id: "tokens", title: "Type, space, radius and colour") { AnyView(GalleryTokens()) }
    ]

    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xl) {
            ForEach(Self.surfaces) { surface in
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    Text(surface.title).font(.castle(.callout, .semibold)).foregroundStyle(p.text)
                    surface.make()
                }
            }
        }
        .padding(CastleSpace.xl)
        .frame(width: 760, alignment: .topLeading)
        .background(p.page)
    }
}

/// A labelled cell of the gallery: the state's name under the component.
struct GalleryCell<Content: View>: View {
    @Environment(\.palette) private var p
    let label: String
    let content: Content
    init(_ label: String, @ViewBuilder content: () -> Content) { self.label = label; self.content = content() }
    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            content
            Text(label).font(.castle(.caption)).foregroundStyle(p.text3)
        }
    }
}

private struct GalleryPanel<Content: View>: View {
    @Environment(\.palette) private var p
    let content: Content
    init(@ViewBuilder content: () -> Content) { self.content = content() }
    var body: some View { content.padding(CastleSpace.l).frame(maxWidth: .infinity, alignment: .leading).background { CardBackground() } }
}

struct GalleryButtons: View {
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                ForEach([CastleButtonKind.primary, .secondary, .plain, .destructive, .destructiveSolid], id: \.self) { kind in
                    HStack(alignment: .bottom, spacing: CastleSpace.xl) {
                        GalleryCell("normal") { Button("Start") {}.buttonStyle(.castle(kind)) }
                        GalleryCell("pressed") { Button("Start") {}.buttonStyle(.castle(kind, forcePressed: true)) }
                        GalleryCell("disabled") { Button("Start") {}.buttonStyle(.castle(kind)).disabled(true) }
                        GalleryCell("big") { Button("Start") {}.buttonStyle(.castle(kind, size: .big)) }
                    }
                }
                HStack(alignment: .bottom, spacing: CastleSpace.xl) {
                    GalleryCell("round action") { Button { } label: { Image(systemName: "terminal") }.buttonStyle(.castle(.secondary, size: .bigIcon)) }
                    GalleryCell("round, pressed") { Button { } label: { Image(systemName: "terminal") }.buttonStyle(.castle(.secondary, size: .bigIcon, forcePressed: true)) }
                    GalleryCell("round, disabled") { Button { } label: { Image(systemName: "terminal") }.buttonStyle(.castle(.secondary, size: .bigIcon)).disabled(true) }
                    GalleryCell("control icon") { Button { } label: { Image(systemName: "gearshape") }.buttonStyle(.castle(.secondary, size: .controlIcon)) }
                    GalleryCell("copy") { CopyButton("Copy", symbol: "doc.on.doc", id: "gallery-copy") { true } }
                    GalleryCell("copy, disabled") { CopyButton("Copy", symbol: "doc.on.doc", id: "gallery-copy-off") { true }.disabled(true) }
                }
            }
        }
    }
}

struct GallerySidebar: View {
    var body: some View {
        GalleryPanel {
            HStack(alignment: .top, spacing: CastleSpace.xl) {
                VStack(spacing: 2) {
                    SidebarRow("Containers", symbol: "shippingbox", selected: true)
                    SidebarRow("Images", symbol: "square.stack.3d.up", hovered: true)
                    SidebarRow("Volumes", symbol: "externaldrive")
                    SidebarRow("Activity", symbol: "bell", badge: 3)
                    SidebarRow("Machines", symbol: "desktopcomputer").disabled(true)
                }
                .frame(width: 200)
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    GalleryCell("badge") { HStack { SidebarBadge(count: 3); SidebarBadge(count: 12) } }
                    GalleryCell("hide sidebar") { HideSidebarButton() }
                    Text("Rows, top to bottom: selected, hovered, normal, with badge, disabled").font(.castle(.caption)).foregroundStyle(.secondary)
                }
            }
        }
    }
}

struct GalleryList: View {
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: 2) {
                SectionHeader("Running", count: 2)
                ListRow("web", subtitle: "nginx:latest · 8080", symbol: "shippingbox", selected: true) { StatusShapeView(.dot) }
                ListRow("db", subtitle: "postgres:17 · 5432", symbol: "shippingbox", hovered: true) { StatusShapeView(.dot) }
                SectionHeader("Stopped", count: 2, open: true, onToggle: {})
                ListRow("worker", subtitle: "Exited (1) 2 hours ago", symbol: "shippingbox", warns: true) { StatusShapeView(.triangle) }
                ListRow("cache", subtitle: "redis:7", symbol: "shippingbox") { StatusShapeView(.ring) }
                ListRow("old", subtitle: "Disabled row", symbol: "shippingbox") { StatusShapeView(.ring) }.disabled(true)
                SectionHeader("Folded", count: 4, open: false, onToggle: {})
            }
        }
    }
}

struct GalleryTabs: View {
    static let tabs = [CastleTabBar.Tab("Info", symbol: "info.circle"), .init("Stats", symbol: "chart.xyaxis.line"), .init("Logs", symbol: "text.alignleft"), .init("Terminal", symbol: "terminal"), .init("Files", symbol: "folder")]
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                GalleryCell("first selected, Logs hovered") { CastleTabBar(Self.tabs, selection: 0, hovered: 2) }
                GalleryCell("third selected") { CastleTabBar(Self.tabs, selection: 2) }
                GalleryCell("disabled") { CastleTabBar(Self.tabs, selection: 0).disabled(true) }
                GalleryCell("segmented choice") { SegmentedChoice(["Cable", "Wi-Fi"], selection: 1) }
            }
        }
    }
}

struct GalleryStatus: View {
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                HStack(spacing: CastleSpace.xl) { ForEach(StatusShape.allCases, id: \.self) { shape in GalleryCell(shape.rawValue) { StatusShapeView(shape) } } }
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    StatusView(.dot, word: "Running", size: .head)
                    StatusView(.bars, word: "Paused", size: .row)
                    StatusView(.arc, word: "Starting…", size: .row)
                    StatusView(.diamond, word: "Waiting for you", size: .row)
                    StatusView(.triangle, word: "Stopped unexpectedly", size: .row)
                    StatusView(.ring, word: "Stopped", size: .row)
                }
                HStack(spacing: CastleSpace.s) { ForEach(Tone.allCases, id: \.self) { StatusDot($0) }; ForEach(Tone.allCases, id: \.self) { Badge($0.rawValue, tone: $0) } }
                Meter(0.62).frame(width: 240)
                IndeterminateMeter().frame(width: 240)
            }
        }
    }
}

struct GalleryForms: View {
    @State private var text = "my-machine"
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                FormGroup("Resources") {
                    FormRow("CPUs", detail: "Cores given to the machine") { Text("4").foregroundStyle(.secondary) }
                    FormRow("Memory", divider: false) { Text("8 GB").foregroundStyle(.secondary) }
                }
                HStack(spacing: CastleSpace.l) {
                    GalleryCell("field") { CastleField("Name", label: "Name", text: $text, width: 180) }
                    GalleryCell("field, empty") { CastleField("Name", label: "Name", text: .constant(""), width: 180) }
                    GalleryCell("card selected") { CardBackground(selected: true).frame(width: 90, height: 44) }
                    GalleryCell("card") { CardBackground().frame(width: 90, height: 44) }
                }
                ForEach([Tone.accent, .orange, .red, .green, .gray], id: \.self) { tone in
                    NoticeBox(tint: tone) { Text("A notice in \(tone.rawValue).").font(.castle(.body)) }
                }
            }
        }
    }
}

struct GalleryPage: View {
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                PageFrame("Containers", subtitle: "5 running") {
                    Button { } label: { Image(systemName: "plus") }.buttonStyle(.castle(.secondary, size: .controlIcon))
                    Button("New Container") {}.buttonStyle(.castle(.primary))
                } content: {
                    QuietNote("Rows go here.")
                }
                .frame(height: 140).clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
                EmptyListView(button: "New Container").frame(height: 190).clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
                Color.clear.frame(height: 60).toast("Copied to the clipboard")
            }
        }
    }
}

struct GalleryTokens: View {
    @Environment(\.palette) private var p
    var body: some View {
        GalleryPanel {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                ForEach(CastleScale.Name.allCases, id: \.self) { Text("\($0.points.formatted()) pt \(String(describing: $0))").font(.castle($0)) }
                HStack(spacing: CastleSpace.m) {
                    ForEach(CastleSpace.steps, id: \.self) { Rectangle().fill(p.accent).frame(width: $0, height: $0) }
                    ForEach(CastleRadius.all, id: \.self) { RoundedRectangle(cornerRadius: $0, style: .continuous).fill(p.fill2).frame(width: 40, height: 40) }
                }
                HStack(spacing: CastleSpace.xs) {
                    ForEach([p.accent, p.accentFill, p.link, p.accentSoft, p.green, p.orange, p.red, p.gray, p.card, p.page, p.sidebar, p.fill, p.sep], id: \.self) { RoundedRectangle(cornerRadius: 4).fill($0).frame(width: 30, height: 30) }
                }
            }
        }
    }
}
