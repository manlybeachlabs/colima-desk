import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Files tab (OrbStack's): the table directly under the toolbar row, columns Name · Date Modified · Size · Kind, folders open in place with
/// disclosure triangles (each read the first time it opens), absolute dates. Copy Path, Download and Open in Terminal are in a row's
/// right-click menu and in the toolbar's ⋯ menu (`FilesMoreMenu`, placed by the page). A selected text file shows a preview under the table.
/// When a link took the tab into another folder, a slim path line over the table leads back.
public struct FilesView: View {
    let store: StoreOf<FilesFeature>
    /// The accessibility ids start with it: the container tab keeps "containers-files"; volumes and images pass their own.
    let idPrefix: String
    /// The page has a Terminal tab to open a folder in.
    let terminal: Bool
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    public init(store: StoreOf<FilesFeature>, idPrefix: String = "containers-files", terminal: Bool = true) {
        self.store = store
        self.idPrefix = idPrefix
        self.terminal = terminal
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if store.path != store.root { pathLine }
            listing.frame(maxWidth: .infinity, maxHeight: .infinity)
            if store.selectedEntry?.kind == .file {
                Rectangle().fill(p.sep).frame(height: 0.5)
                FilesPreviewPane(store: store, idPrefix: idPrefix).frame(height: 180)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .toast(store.toast)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(idPrefix)
        .onAppear { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
    }

    // MARK: Path line (only away from the top)

    private var pathLine: some View {
        HStack(spacing: CastleSpace.s) {
            Button { store.send(.up) } label: { Image(systemName: "chevron.up") }
                .buttonStyle(.castle(.plain, size: .icon)).disabled(!store.canGoUp).help("Enclosing Folder")
                .accessibilityLabel("Up").accessibilityIdentifier("\(idPrefix)-up")
            HStack(spacing: 2) {
                ForEach(Array(store.crumbs.enumerated()), id: \.element.id) { index, crumb in
                    if index > 1 { Image(systemName: "chevron.right").font(.castle(.caption)).foregroundStyle(p.text3) }
                    let last = index == store.crumbs.count - 1
                    Button { store.send(.navigate(crumb.path)) } label: {
                        Text(crumb.name).font(.castle(.caption, last ? .semibold : .regular)).foregroundStyle(last ? p.text : p.link).lineLimit(1)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("\(idPrefix)-crumb-\(index)")
                }
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("\(idPrefix)-path")
            Spacer(minLength: 0)
        }
        .padding(.horizontal, FilesTable.inset + CastleSpace.xs).frame(height: 26)
    }

    // MARK: Table

    @ViewBuilder private var listing: some View {
        switch store.listing {
        case .idle, .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Reading the folder").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier("\(idPrefix)-loading")
        case .failed(let message, let recovery):
            ErrorScreen(title: "Could not open this folder", sentence: Sentences.join(message, recovery), id: "\(idPrefix)-error") { store.send(.refresh) }
        case .loaded:
            VStack(spacing: 0) {
                header
                if store.listingTruncated {
                    QuietNote(FilesText.listingTruncated).padding(.horizontal, FilesTable.inset).padding(.vertical, CastleSpace.xs)
                        .accessibilityIdentifier("\(idPrefix)-truncated")
                }
                if store.entries.isEmpty {
                    EmptyListView(title: FilesText.emptyFolder, sentence: "Nothing is stored directly in \(store.path).").accessibilityIdentifier("\(idPrefix)-empty")
                } else {
                    CastleScroll {
                        LazyVStack(spacing: 0) {
                            ForEach(Array(store.rows.enumerated()), id: \.element.id) { index, row in
                                FilesRow(idPrefix: idPrefix, row: row, striped: index % 2 == 1, selected: store.selection == row.entry.path,
                                         terminal: terminal, send: { store.send($0) })
                            }
                        }
                        .padding(.top, FilesTable.firstRowGap)
                        .padding(.bottom, CastleSpace.l)
                    }
                    // The rows' scroll view carries the list's id (a wrapper with one child would hand its id to the tab's root).
                    .accessibilityIdentifier("\(idPrefix)-list")
                }
            }
        }
    }

    private var header: some View {
        HStack(spacing: 0) {
            headerButton("Name", .name).padding(.leading, FilesTable.nameStart).frame(maxWidth: .infinity, alignment: .leading)
            headerCell { headerButton("Date Modified", .modified) }.frame(width: FilesTable.dateWidth, alignment: .leading)
            headerCell { headerButton("Size", .size) }.frame(width: FilesTable.sizeWidth, alignment: .leading)
            headerCell { Text("Kind").font(.castle(.body)).foregroundStyle(p.text) }.frame(width: FilesTable.kindWidth, alignment: .leading)
        }
        .padding(.horizontal, FilesTable.inset)
        .frame(height: FilesTable.headerHeight)
        .overlay(alignment: .bottom) { Rectangle().fill(p.sep).frame(height: 0.5) }
        .accessibilityElement(children: .contain).accessibilityIdentifier("\(idPrefix)-header")
    }

    /// A column title after the first: a hairline on its left, as the reference's table header.
    private func headerCell<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: CastleSpace.s) {
            Rectangle().fill(p.sep).frame(width: 0.5, height: 16)
            content()
        }
    }

    private func headerButton(_ title: String, _ column: FilesMath.Column) -> some View {
        let active = store.sortColumn == column
        return Button { store.send(.sort(column)) } label: {
            HStack(spacing: 3) {
                Text(title).font(.castle(.body)).foregroundStyle(p.text)
                if active { Image(systemName: store.sortAscending ? "chevron.up" : "chevron.down").font(.castle(.caption)).foregroundStyle(p.text2) }
            }
        }
        .buttonStyle(.plain).accessibilityIdentifier("\(idPrefix)-sort-\(column.rawValue)")
    }
}

/// The table's places, measured on the reference app's Files tab: a 28 pt header, rows of 20 pt starting 5 pt under it, 10 pt in from the
/// column's edges, Date Modified 178, Size 86, Kind 85 wide, the name 36 pt after the row's start (triangle and icon before it).
public enum FilesTable {
    public static let headerHeight: CGFloat = 28
    public static let firstRowGap: CGFloat = 5
    public static let rowHeight: CGFloat = 20
    public static let inset: CGFloat = 10
    public static let indent: CGFloat = 16
    public static let nameStart: CGFloat = 36
    public static let dateWidth: CGFloat = 178
    public static let sizeWidth: CGFloat = 86
    public static let kindWidth: CGFloat = 85
}

/// The toolbar's ⋯ menu of the Files tab: Copy Path, Download, Open in Terminal (where the page has a Terminal tab), Refresh.
/// Ids: `<idPrefix>-more`.
public struct FilesMoreMenu: View {
    let store: StoreOf<FilesFeature>
    let idPrefix: String
    let terminal: Bool
    @Environment(\.isStaticRender) private var isStatic

    public init(store: StoreOf<FilesFeature>, idPrefix: String = "containers-files", terminal: Bool = true) {
        self.store = store; self.idPrefix = idPrefix; self.terminal = terminal
    }

    public var body: some View {
        let label = Image(systemName: "ellipsis")
        if isStatic {
            Button {} label: { label }.buttonStyle(ToolbarIconButtonStyle()).accessibilityIdentifier("\(idPrefix)-more")
        } else {
            Menu {
                Button("Copy Path") { store.send(.copyPath) }
                Button("Download") { store.send(.download) }.disabled(store.selectedEntry?.kind != .file)
                if terminal { Button("Open in Terminal") { store.send(.openInTerminal) } }
                Divider()
                Button("Refresh") { store.send(.refresh) }
            } label: { label }
                .menuStyle(.button).buttonStyle(ToolbarIconButtonStyle()).menuIndicator(.hidden).fixedSize()
                .help("More").accessibilityLabel("More").accessibilityIdentifier("\(idPrefix)-more")
        }
    }
}

struct FilesRow: View {
    @Environment(\.palette) private var p
    let idPrefix: String
    let row: FilesFeature.State.Row
    let striped: Bool
    let selected: Bool
    let terminal: Bool
    let send: (FilesFeature.Action) -> Void
    @State private var hover = false

    private var entry: FileEntry { row.entry }

    private var symbol: String {
        switch entry.kind {
        case .directory: "folder.fill"
        case .symlink: "doc.badge.arrow.up"
        case .file: "doc"
        case .other: "questionmark.square.dashed"
        }
    }

    var body: some View {
        HStack(spacing: 0) {
            HStack(spacing: 0) {
                Color.clear.frame(width: CGFloat(row.depth) * FilesTable.indent, height: 1)
                disclosure.frame(width: 16)
                Image(systemName: symbol).font(.system(size: CastleScale.body)).foregroundStyle(entry.kind == .directory ? p.link : p.text2)
                    .frame(width: 20).accessibilityHidden(true)
                Text(entry.name).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle).padding(.leading, CastleSpace.xs)
                if case .failed(let message) = row.folder {
                    Text(message).font(.castle(.caption)).foregroundStyle(p.redInk).lineLimit(1).padding(.leading, CastleSpace.s)
                } else if row.folder == .loading {
                    Text("Reading…").font(.castle(.caption)).foregroundStyle(p.text3).padding(.leading, CastleSpace.s)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            cell(FilesText.modified(entry.modified)).frame(width: FilesTable.dateWidth, alignment: .leading)
            cell(entry.kind == .file ? FilesText.size(entry.size) : "").monospacedDigit().frame(width: FilesTable.sizeWidth, alignment: .leading)
            cell(FilesText.kind(entry.kind)).frame(width: FilesTable.kindWidth, alignment: .leading)
        }
        .padding(.horizontal, CastleSpace.xs)
        .frame(height: FilesTable.rowHeight)
        .background(RoundedRectangle(cornerRadius: 5, style: .continuous).fill(selected ? p.rowSelected : (hover ? p.rowHover : (striped ? p.fill.opacity(0.55) : .clear))))
        .padding(.horizontal, FilesTable.inset - CastleSpace.xs)
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { send(.open(entry.path)) }
        .onTapGesture { send(.select(entry.path)) }
        .onHover { hover = $0 }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(entry.name), \(FilesText.kind(entry.kind))\(entry.kind == .file ? ", " + FilesText.size(entry.size) : "")")
        .accessibilityValue(row.folder == .open || row.folder == .empty ? "open" : "")
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        // AXPress is a click: a file is selected (its preview shows), a folder opens or closes in place, a link to a folder is followed.
        .accessibilityAction { send(entry.kind == .file ? .select(entry.path) : .open(entry.path)) }
        .accessibilityIdentifier("\(idPrefix)-row-\(entry.name)")
        // After the element is built, so Accessibility's Show Menu reaches it.
        .contextMenu {
            Button("Copy Path") { send(.rowMenu(entry.path, .copyPath)) }
            if entry.kind == .file { Button("Download") { send(.rowMenu(entry.path, .download)) } }
            if terminal { Button("Open in Terminal") { send(.rowMenu(entry.path, .openInTerminal)) } }
        }
    }

    @ViewBuilder private var disclosure: some View {
        if row.folder != nil {
            Button { send(.toggle(entry.path)) } label: {
                Image(systemName: "chevron.right").font(.system(size: 10, weight: .semibold)).foregroundStyle(p.text2)
                    .rotationEffect(.degrees(row.folder == .closed || row.folder == nil ? 0 : 90))
                    .frame(width: 16, height: FilesTable.rowHeight).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(row.folder == .closed ? "Open \(entry.name)" : "Close \(entry.name)")
            .accessibilityIdentifier("\(idPrefix)-toggle-\(entry.name)")
        } else {
            Color.clear
        }
    }

    private func cell(_ text: String) -> some View {
        Text(text).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).padding(.leading, CastleSpace.s + 0.5)
    }
}

struct FilesPreviewPane: View {
    @Environment(\.palette) private var p
    let store: StoreOf<FilesFeature>
    let idPrefix: String

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            if let entry = store.selectedEntry {
                Text(entry.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                Text(Sentences.join(entry.path, entry.kind == .file ? FilesText.size(entry.size) : nil, entry.mode.isEmpty ? nil : entry.mode))
                    .font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(2).truncationMode(.middle)
            }
            Divider().overlay(p.sep)
            switch store.preview {
            case .none: EmptyView()
            case .loading: IndeterminateMeter()
            case .text(let text, let truncated):
                CastleScroll {
                    Text(text).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text)
                        .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .topLeading)
                }
                if truncated { QuietNote("Only the start of the file is shown.") }
            case .unavailable(let why):
                Text(why).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("\(idPrefix)-no-preview")
            }
            Spacer(minLength: 0)
        }
        .padding(CastleSpace.m)
        .frame(maxHeight: .infinity, alignment: .topLeading)
        .background { CardBackground() }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("\(idPrefix)-preview")
    }
}
