import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Images page view.
public struct ImagesView: View {
    @Bindable var store: StoreOf<ImagesFeature>
    @Environment(\.palette) private var p
    @FocusState private var searchFocused: Bool

    public init(store: StoreOf<ImagesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow("Images", subtitle: store.subtitle) { toolbar }
            content
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .overlay(alignment: .top) { pruneNote }
        .confirmOverlay(isPresented: store.dialog != nil) { dialog }
        .toast(store.toast)
        .sheet(item: $store.scope(state: \.pull, action: \.pull)) { pullStore in
            PullSheetView(store: pullStore)
        }
        .background { shortcuts }
        .bind($store.searchFocused.sending(\.setSearchFocused), to: $searchFocused)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-images")
        .onAppear { store.send(.onAppear) }
    }

    // MARK: Toolbar

    private var toolbar: some View {
        HStack(spacing: CastleSpace.s) {
            Button { store.send(.refreshTapped) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(.castle(.secondary, size: .icon))
                .accessibilityLabel("Refresh").accessibilityIdentifier("images-refresh")
                .help("Refresh (⌘R)")
            Button("Prune Unused…") { store.send(.pruneTapped) }
                .buttonStyle(.castle(.secondary))
                .disabled(store.phase != .loaded || store.isWorking || store.state.prunable(all: true).isEmpty)
                .help(store.phase == .loaded && store.state.prunable(all: true).isEmpty ? "No image is unused" : "Remove the images no container uses")
                .accessibilityIdentifier("images-prune")
            Button { store.send(.pullTapped) } label: { IconLabel("Pull Image", symbol: "arrow.down.circle") }
                .buttonStyle(.castle(.primary))
                .disabled(store.phase != .loaded)
                .accessibilityIdentifier("images-pull")
        }
    }

    /// Keys that only the page can carry: Delete selected (off while the Search field has the keyboard, so ⌘⌫ there still deletes text) and Escape.
    /// Pull, Prune, Refresh and Search are menu commands (`ImagesCommands`), forwarded by the app root.
    private var shortcuts: some View {
        Group {
            if !searchFocused {
                Button("Delete") { store.send(.deleteSelectedTapped) }.keyboardShortcut(.delete, modifiers: .command).accessibilityIdentifier("images-delete-shortcut")
            }
            if store.dialog == nil, store.pull == nil {
                Button("Clear selection") { store.send(.escapePressed) }.keyboardShortcut(.cancelAction).accessibilityIdentifier("images-escape")
            }
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    // MARK: Content

    @ViewBuilder private var content: some View {
        switch store.phase {
        case .idle, .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Loading images…").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityElement(children: .combine).accessibilityIdentifier("images-loading")
        case .noMachine:
            ResourceEmptyState(.images, reason: .noMachine) { store.send(.openMachinesTapped) }
        case let .failed(error):
            ErrorScreen(title: "Images are not available", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: ". "),
                        actionTitle: "Try Again", details: "\(error.code.rawValue): \(error.message)", id: "images-error") { store.send(.refreshTapped) }
        case .loaded:
            if store.images.isEmpty {
                ResourceEmptyState(.images) { store.send(.pullTapped) }
            } else {
                list
            }
        }
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            searchField.padding(.horizontal, CastleSpace.pageMargin)
            if store.rows.isEmpty {
                noMatches
            } else {
                VStack(spacing: 0) {
                    header
                    CastleScroll {
                        LazyVStack(spacing: 0) {
                            ForEach(store.rows) { row in rowView(row) }
                        }
                    }
                }
                .background { CardBackground() }
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
                .padding(.horizontal, CastleSpace.pageMargin)
                if let row = store.selectedRow { details(row).padding(.horizontal, CastleSpace.pageMargin) }
            }
            Spacer(minLength: 0).frame(height: CastleSpace.l)
        }
    }

    private var searchField: some View {
        HStack(spacing: CastleSpace.s) {
            Image(systemName: "magnifyingglass").foregroundStyle(p.text3).accessibilityHidden(true)
            CastleField("Search", label: "Search images", text: $store.search.sending(\.searchChanged))
                .focused($searchFocused)
                .accessibilityIdentifier("images-search")
            if store.isFiltering {
                Button { store.send(.clearSearchTapped) } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(p.text3) }
                    .buttonStyle(.plain).accessibilityLabel("Clear search").accessibilityIdentifier("images-search-clear")
            }
        }
        .padding(.horizontal, CastleSpace.m).frame(height: CastleSpace.controlHeight)
        .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(p.fill))
    }

    private var noMatches: some View {
        VStack(spacing: CastleSpace.m) {
            Text("No images match").font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
            Text("Nothing has “\(store.search)” in its name, tag or id.").font(.castle(.body)).foregroundStyle(p.text2).lineLimit(2).multilineTextAlignment(.center)
            Button("Clear Search") { store.send(.clearSearchTapped) }.buttonStyle(.castle(.secondary, size: .big)).accessibilityIdentifier("images-clear-search")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-no-match")
    }

    // MARK: Table

    private enum Column {
        static let tag: CGFloat = 130
        static let size: CGFloat = 84
        static let created: CGFloat = 112
        static let inUse: CGFloat = 104
        static let action: CGFloat = 34
    }

    private var header: some View {
        HStack(spacing: CastleSpace.m) {
            headerButton(.repository).frame(maxWidth: .infinity, alignment: .leading)
            Text("Tag").frame(width: Column.tag, alignment: .leading)
            headerButton(.size).frame(width: Column.size, alignment: .trailing)
            headerButton(.created).frame(width: Column.created, alignment: .leading)
            headerButton(.inUse).frame(width: Column.inUse, alignment: .leading)
            Color.clear.frame(width: Column.action, height: 1)
        }
        .fixedSize(horizontal: false, vertical: true)
        .font(.castle(.caption, .semibold)).foregroundStyle(p.text2)
        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s)
        .overlay(alignment: .bottom) { Rectangle().fill(p.sep).frame(height: 1) }
        .accessibilityElement(children: .contain)
    }

    private func headerButton(_ field: SortField) -> some View {
        let active = store.sort == field
        return Button { store.send(.sortTapped(field)) } label: {
            HStack(spacing: CastleSpace.xs) {
                Text(field.title)
                if active { Image(systemName: store.ascending ? "chevron.up" : "chevron.down").font(.castle(.caption)).accessibilityHidden(true) }
            }
            .foregroundStyle(active ? p.text : p.text2)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Sort by \(field.title)")
        .accessibilityValue(active ? (store.ascending ? "ascending" : "descending") : "")
        .accessibilityAddTraits(active ? .isSelected : [])
        .accessibilityIdentifier("images-sort-\(field.rawValue)")
    }

    private func rowView(_ row: ImageRow) -> some View {
        let selected = store.selection == row.id
        return HStack(spacing: CastleSpace.m) {
            Button { store.send(.rowTapped(row.id)) } label: {
                HStack(spacing: CastleSpace.m) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(row.repository).font(.castle(.body, .medium)).foregroundStyle(row.reference == nil ? p.text2 : p.text).lineLimit(1).truncationMode(.middle)
                        if row.reference == nil { Text(row.image.shortID).font(.castle(.caption)).foregroundStyle(p.text3).lineLimit(1) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Text(row.tag).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail).frame(width: Column.tag, alignment: .leading)
                    Text(PlainSize.disk(row.image.sizeBytes)).font(.castle(.body)).foregroundStyle(p.text2).frame(width: Column.size, alignment: .trailing)
                    Text(ImagesFormat.created(row.image.created, now: store.now)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).frame(width: Column.created, alignment: .leading)
                    Group {
                        if row.image.containers > 0 { Badge(ImagesFormat.inUse(row.image.containers), tone: .accent) } else { Text("Unused").foregroundStyle(p.text3) }
                    }
                    .font(.castle(.body)).frame(width: Column.inUse, alignment: .leading)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(selected ? [.isSelected, .isButton] : .isButton)
            .accessibilityIdentifier("images-row-\(row.idSuffix)")

            Button { store.send(.deleteTapped(row.id)) } label: { Image(systemName: "trash").foregroundStyle(row.image.containers > 0 ? p.text3 : p.redInk) }
                .buttonStyle(.plain).frame(width: Column.action, height: Column.action)
                .accessibilityLabel("Delete \(row.displayName)")
                .accessibilityIdentifier("images-delete-\(row.idSuffix)")
                .help(row.image.containers > 0 ? "In use: remove the containers first" : "Delete image")
        }
        .padding(.horizontal, CastleSpace.m).frame(minHeight: CastleSpace.rowMinHeight)
        .background(selected ? p.rowSelected : Color.clear)
        .overlay { if selected { Rectangle().strokeBorder(p.rowSelectedOutline, lineWidth: 2) } }
        .overlay(alignment: .bottom) { Rectangle().fill(p.sep).frame(height: 1) }
    }

    private func details(_ row: ImageRow) -> some View {
        let image = row.image
        return VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text(row.displayName).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
            detail("Image ID", image.id)
            detail("Tags", image.tags.isEmpty ? "None" : image.tags.joined(separator: ", "))
            if !image.architecture.isEmpty { detail("Architecture", image.architecture) }
            detail("Size", PlainSize.disk(image.sizeBytes))
            detail("Created", image.created.formatted(date: .abbreviated, time: .omitted))
            if image.containers == 0 {
                detail("Used by", "No containers")
            } else if store.users.isEmpty {
                detail("Used by", ImagesFormat.count(image.containers, "container"))
            } else {
                ForEach(Array(store.users.enumerated()), id: \.element.id) { index, user in
                    HStack(alignment: .firstTextBaseline, spacing: CastleSpace.m) {
                        Text(index == 0 ? "Used by" : "").font(.castle(.caption)).foregroundStyle(p.text2).frame(width: 100, alignment: .leading)
                        Button { store.send(.showUserTapped(user.id)) } label: {
                            Text(user.name).font(.castle(.body)).foregroundStyle(p.accentInk).lineLimit(1).truncationMode(.middle)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Show container \(user.name)").accessibilityIdentifier("images-container-\(user.name)")
                    }
                }
            }
        }
        .padding(CastleSpace.m).frame(maxWidth: .infinity, alignment: .leading)
        .background { CardBackground() }
        .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-details")
    }

    private func detail(_ term: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.m) {
            Text(term).font(.castle(.caption)).foregroundStyle(p.text2).frame(width: 100, alignment: .leading)
            Text(value).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
        }
    }

    // MARK: Prune note and dialogs

    @ViewBuilder private var pruneNote: some View {
        if let note = store.pruneNote {
            NoticeBox(tint: .green) {
                HStack(spacing: CastleSpace.m) {
                    Text("Freed \(PlainSize.disk(note.reclaimedBytes)) · \(ImagesFormat.count(note.removed, "image")) removed").font(.castle(.body)).foregroundStyle(p.text)
                    Spacer(minLength: CastleSpace.m)
                    Button("Dismiss") { store.send(.dismissPruneNote) }.buttonStyle(.castle(.plain, size: .small)).accessibilityIdentifier("images-prune-note-dismiss")
                }
            }
            .padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.xl * 2 + CastleSpace.s)
            .accessibilityIdentifier("images-prune-note")
        }
    }

    @ViewBuilder private var dialog: some View {
        switch store.dialog {
        case let .delete(row):
            ConfirmDialog("Delete \(row.displayName)?",
                          message: row.reference != nil && row.image.tags.count > 1
                              ? "Only this tag is removed; the image stays under its other tags. You can pull it again later."
                              : "This frees \(PlainSize.disk(row.image.sizeBytes)). You can pull it again later.",
                          confirmTitle: "Delete", isDestructive: true, id: "images-delete-confirm",
                          confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.dialogDismissed) })
        case let .blocked(row):
            ConfirmDialog("\(row.displayName) is in use",
                          message: "\(ImagesFormat.count(row.image.containers, "container")) \(row.image.containers == 1 ? "uses" : "use") this image. Remove \(row.image.containers == 1 ? "it" : "them") first, then delete the image.",
                          confirmTitle: "Show Containers", cancelTitle: "OK", id: "images-blocked",
                          confirm: { store.send(.blockedShowContainersTapped) }, cancel: { store.send(.dialogDismissed) })
        case .prune:
            let list = store.state.prunable(all: store.pruneAlsoTagged)
            ConfirmDialog("Prune unused images?",
                          message: list.isEmpty ? "No images match. Nothing would be removed."
                              : "\(ImagesFormat.count(list.count, "image")) would be removed and \(PlainSize.disk(list.reduce(0) { $0 + $1.sizeBytes })) freed.",
                          confirmTitle: "Prune", isDestructive: true,
                          checkbox: ConfirmCheckbox("Also remove unused images that have a tag", isOn: store.pruneAlsoTagged) { store.send(.pruneAlsoTaggedChanged($0)) },
                          id: "images-prune-confirm",
                          confirm: { store.send(.pruneConfirmed) }, cancel: { store.send(.dialogDismissed) })
        case nil:
            EmptyView()
        }
    }
}
