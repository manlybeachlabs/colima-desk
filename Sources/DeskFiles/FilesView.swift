import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Files tab: a path bar over a list (folders first, size, modified) with a preview of the selected text file beside it.
public struct FilesView: View {
    let store: StoreOf<FilesFeature>
    /// The accessibility ids start with it: the container tab keeps "containers-files"; volumes and images pass their own.
    let idPrefix: String
    @Environment(\.palette) private var p

    public init(store: StoreOf<FilesFeature>, idPrefix: String = "containers-files") {
        self.store = store
        self.idPrefix = idPrefix
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            toolbar
            HStack(alignment: .top, spacing: CastleSpace.m) {
                listing.frame(maxWidth: .infinity, maxHeight: .infinity)
                if store.selection != nil { FilesPreviewPane(store: store, idPrefix: idPrefix).frame(width: 300) }
            }
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .toast(store.toast)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(idPrefix)
        .onAppear { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
    }

    // MARK: Path bar and actions

    private var toolbar: some View {
        HStack(spacing: CastleSpace.s) {
            Button { store.send(.up) } label: { Image(systemName: "chevron.up") }
                .buttonStyle(.castle(.secondary)).disabled(!store.canGoUp).help("Up one folder")
                .accessibilityLabel("Up").accessibilityIdentifier("\(idPrefix)-up")
            pathBar.frame(maxWidth: .infinity, alignment: .leading)
            Button { store.send(.refresh) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(.castle(.secondary)).help("Reload").accessibilityLabel("Reload").accessibilityIdentifier("\(idPrefix)-refresh")
            Button("Copy Path") { store.send(.copyPath) }
                .buttonStyle(.castle(.secondary)).accessibilityIdentifier("\(idPrefix)-copy-path")
            Button("Download") { store.send(.download) }
                .buttonStyle(.castle(.primary)).disabled(store.selectedEntry?.kind != .file).accessibilityIdentifier("\(idPrefix)-download")
        }
    }

    @Environment(\.isStaticRender) private var isStatic

    private var pathBar: some View {
        Group {
            if isStatic { crumbRow } else { ScrollView(.horizontal, showsIndicators: false) { crumbRow } }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("\(idPrefix)-path")
    }

    private var crumbRow: some View {
            HStack(spacing: 2) {
                ForEach(Array(store.crumbs.enumerated()), id: \.element.id) { index, crumb in
                    if index > 1 { Image(systemName: "chevron.right").font(.castle(.caption)).foregroundStyle(p.text3) }
                    let last = index == store.crumbs.count - 1
                    Button { store.send(.navigate(crumb.path)) } label: {
                        Text(crumb.name).font(.castle(.body, last ? .semibold : .regular)).foregroundStyle(last ? p.text : p.link).lineLimit(1)
                            .padding(.horizontal, CastleSpace.xs).padding(.vertical, 3)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("\(idPrefix)-crumb-\(index)")
                }
            }
    }

    // MARK: List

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
            if store.entries.isEmpty {
                EmptyListView(title: FilesText.emptyFolder, sentence: "Nothing is stored directly in \(store.path).").accessibilityIdentifier("\(idPrefix)-empty")
            } else {
                VStack(spacing: 0) {
                    header
                    Divider().overlay(p.sep)
                    if store.listingTruncated {
                        QuietNote(FilesText.listingTruncated).padding(CastleSpace.s).accessibilityIdentifier("\(idPrefix)-truncated")
                        Divider().overlay(p.sep)
                    }
                    CastleScroll {
                        LazyVStack(spacing: 0) {
                            ForEach(store.entries) { entry in
                                FilesRow(idPrefix: idPrefix, entry: entry, selected: store.selection == entry.path) {
                                    store.send(entry.kind == .file ? .select(entry.path) : .open(entry.path))
                                }
                            }
                        }
                    }
                }
                .background { CardBackground() }
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
                .accessibilityElement(children: .contain).accessibilityIdentifier("\(idPrefix)-list")
            }
        }
    }

    private var header: some View {
        HStack(spacing: CastleSpace.s) {
            headerButton("Name", .name).frame(maxWidth: .infinity, alignment: .leading)
            headerButton("Size", .size).frame(width: 80, alignment: .trailing)
            headerButton("Modified", .modified).frame(width: 100, alignment: .trailing)
        }
        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.xs + 2)
    }

    private func headerButton(_ title: String, _ column: FilesMath.Column) -> some View {
        let active = store.sortColumn == column
        return Button { store.send(.sort(column)) } label: {
            HStack(spacing: 3) {
                Text(title).font(.castle(.caption, .semibold))
                if active { Image(systemName: store.sortAscending ? "chevron.up" : "chevron.down").font(.castle(.caption)) }
            }
            .foregroundStyle(active ? p.text : p.text2)
        }
        .buttonStyle(.plain).accessibilityIdentifier("\(idPrefix)-sort-\(column.rawValue)")
    }
}

struct FilesRow: View {
    @Environment(\.palette) private var p
    let idPrefix: String
    let entry: FileEntry
    let selected: Bool
    let action: () -> Void
    @State private var hover = false

    private var symbol: String {
        switch entry.kind {
        case .directory: "folder"
        case .symlink: "link"
        case .file: "doc"
        case .other: "questionmark.square.dashed"
        }
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: symbol).font(.system(size: CastleScale.body)).foregroundStyle(entry.kind == .directory ? p.accent : p.text2).frame(width: 20)
                VStack(alignment: .leading, spacing: 0) {
                    Text(entry.name).font(.castle(.body, entry.kind == .directory ? .medium : .regular)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                    if entry.kind == .symlink, let target = entry.linkTarget {
                        Text("→ \(target)").font(.castle(.caption)).foregroundStyle(p.text3).lineLimit(1).truncationMode(.middle)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Text(entry.kind == .file ? FilesText.size(entry.size) : "–").font(.castle(.body)).monospacedDigit().foregroundStyle(p.text2).frame(width: 80, alignment: .trailing)
                Text(FilesText.modified(entry.modified)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).frame(width: 100, alignment: .trailing)
            }
            .padding(.horizontal, CastleSpace.m).frame(minHeight: 32)
            .background(selected ? p.rowSelected : (hover ? p.rowHover : Color.clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityLabel("\(entry.name), \(entry.kind == .directory ? "folder" : FilesText.size(entry.size))")
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier("\(idPrefix)-row-\(entry.name)")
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
