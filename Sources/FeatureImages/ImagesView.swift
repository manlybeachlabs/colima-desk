import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import DeskTerminal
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
        Group {
            if EngineUnavailable.showsEngineOff(store.engine, hasAnswer: store.hasAnswer) {
                // The one engine-off state (T12), whatever the list did last; nothing while the shell does not know yet.
                VStack(alignment: .leading, spacing: 0) {
                    PageTitleRow("Images")
                    EngineOffPage(engine: store.engine, noun: "images", idPrefix: "images") { store.send(.engineOff($0)) }
                }
            } else if let wait = store.dockerWait, !store.hasAnswer {
                // T12: Colima runs and Docker does not answer yet: the starting state stays (never blank, never Loading).
                VStack(alignment: .leading, spacing: 0) {
                    PageTitleRow("Images")
                    DockerWaitPage(wait: wait, noun: "images", idPrefix: "images")
                }
            } else if listing {
                listAndDetail
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    PageTitleRow("Images", subtitle: store.subtitle) { toolbar }
                    content
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .overlay(alignment: .top) { pruneNote }
        .confirmOverlay(isPresented: store.dialog != nil) { dialog }
        .toast(store.toast)
        .sheet(item: $store.scope(state: \.pull, action: \.pull)) { pullStore in
            PullSheetView(store: pullStore)
        }
        .sheet(item: $store.scope(state: \.importing, action: \.importing)) { importStore in
            ImportSheetView(store: importStore)
        }
        .background { shortcuts }
        .bind($store.searchFocused.sending(\.setSearchFocused), to: $searchFocused)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-images")
        .onAppear { store.send(.onAppear); store.send(.eventsStarted) }
        .onDisappear { store.send(.eventsStopped) }
        // The events follow the machine the page shows.
        .onChange(of: store.machine) { store.send(.eventsStarted) }
        .onChange(of: store.engine) { store.send(.engineChanged) }
    }

    // MARK: Toolbar

    private var listing: Bool { store.phase == .loaded && !store.images.isEmpty }

    /// Refresh, Prune and Pull as icons in the list column's title row (the column is 352 wide).
    private var toolbar: some View {
        HStack(spacing: CastleSpace.s) {
            Button { store.send(.refreshTapped) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(.castle(.secondary, size: .controlIcon))
                .accessibilityLabel("Refresh").accessibilityIdentifier("images-refresh")
                .help("Refresh (⌘R)")
            Button { store.send(.pruneTapped) } label: { Image(systemName: "trash.slash") }
                .buttonStyle(.castle(.secondary, size: .controlIcon))
                .disabled(store.phase != .loaded || store.isWorking || store.state.prunable(all: true).isEmpty)
                .help(store.phase == .loaded && store.state.prunable(all: true).isEmpty ? "No image is unused" : "Prune Unused… (⇧⌘K)")
                .accessibilityLabel("Prune Unused…")
                .accessibilityIdentifier("images-prune")
            Button { store.send(.importTapped) } label: { Image(systemName: "square.and.arrow.down") }
                .buttonStyle(.castle(.secondary, size: .controlIcon))
                .disabled(store.phase != .loaded)
                .help("Import Image… (⇧⌘I): load an archive made by docker save")
                .accessibilityLabel("Import")
                .accessibilityIdentifier("images-import")
            Button { store.send(.pullTapped) } label: { Image(systemName: "arrow.down.circle") }
                .buttonStyle(.castle(.primary, size: .controlIcon))
                .disabled(store.phase != .loaded)
                .help("Pull Image (⌘N)")
                .accessibilityLabel("Pull Image")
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
            if store.dialog == nil, store.pull == nil, store.importing == nil {
                Button("Clear selection") { store.send(.escapePressed) }.keyboardShortcut(.cancelAction).accessibilityIdentifier("images-escape")
            }
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    // MARK: Content

    @ViewBuilder private var content: some View {
        switch store.phase {
        case .idle:
            // Nothing to say yet; the mark lets a flow guard against this blank (`expect_never images-blank`, T12).
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityElement().accessibilityIdentifier("images-blank")
        case .loading:
            DelayedLoading(noun: "images", id: "images-loading")
        case let .failed(error):
            ErrorScreen(title: "Images are not available", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: ". "),
                        actionTitle: "Try Again", details: "\(error.code.rawValue): \(error.message)", id: "images-error") { store.send(.refreshTapped) }
        case .loaded:
            EmptyListView(symbol: "shippingbox", title: "No images", line: "Pull an image and it shows up here.",
                          primary: ("Pull Image", { store.send(.pullTapped) }), id: "images-empty")
        }
    }

    private var listAndDetail: some View {
        let inUse = store.rows.filter { $0.image.containers > 0 }
        let unused = store.rows.filter { $0.image.containers == 0 }
        return ListDetailPage("Images", subtitle: store.subtitle, resource: "images", hasDetail: store.selectedRow != nil, controls: { toolbar }, toolbar: { searchRow }, list: {
            if store.rows.isEmpty {
                noMatches
            } else {
                CastleScroll {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        if !inUse.isEmpty {
                            SectionHeader("In Use", count: inUse.count)
                            ForEach(inUse) { row in rowView(row) }
                        }
                        if !unused.isEmpty {
                            SectionHeader("Unused", count: unused.count)
                            ForEach(unused) { row in rowView(row) }
                        }
                    }
                    .padding(.horizontal, CastleSpace.s).padding(.bottom, CastleSpace.xl)
                }
                .accessibilityElement(children: .contain).accessibilityIdentifier("images-list")
            }
        }, detail: {
            if let row = store.selectedRow { details(row).padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.l) }
        })
    }

    private var searchRow: some View {
        HStack(spacing: CastleSpace.s) {
            HStack(spacing: CastleSpace.xs) {
                Image(systemName: "magnifyingglass").font(.castle(.body)).foregroundStyle(p.text3).accessibilityHidden(true)
                CastleField("Search", label: "Search images", text: $store.search.sending(\.searchChanged))
                    .focused($searchFocused)
                    .accessibilityIdentifier("images-search")
                if store.isFiltering {
                    Button { store.send(.clearSearchTapped) } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(p.text3) }
                        .buttonStyle(.plain).accessibilityLabel("Clear search").accessibilityIdentifier("images-search-clear")
                }
            }
            sortMenu
        }
    }

    @ViewBuilder private var sortMenu: some View {
        let label = IconLabel(store.sort.title, symbol: "arrow.up.arrow.down")
        Menu {
            ForEach(SortField.allCases, id: \.self) { field in
                Button { store.send(.sortTapped(field)) } label: {
                    if field == store.sort { Label("\(field.title) \(store.ascending ? "↑" : "↓")", systemImage: "checkmark") } else { Text(field.title) }
                }
            }
        } label: { label }
            .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("Sort by \(store.sort.title)")
            .accessibilityIdentifier("images-sort")
    }

    private var noMatches: some View {
        VStack(spacing: CastleSpace.m) {
            Text("No images match").font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
            Text("Nothing has “\(store.search)” in its name, tag or id.").font(.castle(.body)).foregroundStyle(p.text2).lineLimit(3).multilineTextAlignment(.center)
            Button("Clear Search") { store.send(.clearSearchTapped) }.buttonStyle(.castle(.secondary, size: .big)).accessibilityIdentifier("images-clear-search")
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-no-match")
    }

    private func rowView(_ row: ImageRow) -> some View {
        let selected = store.selection == row.id
        let inUse = row.image.containers > 0
        let subtitle = [row.reference == nil ? row.image.shortID : row.tag, ImagesFormat.created(row.image.created, now: store.now)].joined(separator: " · ")
        return HStack(spacing: CastleSpace.xs) {
            ListRow(row.repository, subtitle: subtitle, symbol: "shippingbox", selected: selected, middleTruncation: true, trailing: {
                if let arch = ImageArch.badge(row.image.architecture, native: store.nativeArch) {
                    // Not the machine's own architecture: it runs under emulation (OrbStack's amber "amd64").
                    Badge(arch, tone: .orange).help("Built for \(arch): runs under emulation on this machine")
                }
                Text(PlainSize.disk(row.image.sizeBytes)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1)
            }, action: { store.send(.rowTapped(row.id)) })
            .help(row.displayName)
            .accessibilityIdentifier("images-row-\(row.idSuffix)")
            .overlay(alignment: .trailing) {
                // The badge as its own element (the row combines its children): a flow finds it here.
                if let arch = ImageArch.badge(row.image.architecture, native: store.nativeArch) {
                    Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel(arch).accessibilityValue(arch)
                        .accessibilityIdentifier("images-row-\(row.idSuffix)-arch")
                }
            }
            .contextMenu {
                if let reference = row.reference {
                    Button("Run…") { store.send(.runTapped(reference)) }.accessibilityIdentifier("images-row-\(row.idSuffix)-run")
                    Divider()
                }
                Button("Delete…") { store.send(.deleteTapped(row.id)) }
            }
            Button { store.send(.deleteTapped(row.id)) } label: { Image(systemName: "trash").font(.castle(.body)).foregroundStyle(inUse ? p.text3.opacity(0.5) : p.text2) }
                .buttonStyle(.castle(.plain, size: .icon))
                .accessibilityLabel("Delete \(row.displayName)")
                .accessibilityIdentifier("images-delete-\(row.idSuffix)")
                .help(inUse ? "In use: remove the containers first" : "Delete image")
        }
    }

    private func details(_ row: ImageRow) -> some View {
        let image = row.image
        return CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                HStack(alignment: .firstTextBaseline) {
                    Text(row.displayName).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(2).truncationMode(.middle).textSelection(.enabled)
                    Spacer(minLength: CastleSpace.s)
                    Button { store.send(.escapePressed) } label: { Image(systemName: "xmark").font(.castle(.body)) }
                        .buttonStyle(.castle(.plain, size: .icon)).accessibilityLabel("Close details").accessibilityIdentifier("images-detail-close")
                }
                if let reference = row.reference {
                    Button { store.send(.runTapped(reference)) } label: { IconLabel("Run…", symbol: "play") }
                        .buttonStyle(.castle(.secondary, size: .small)).help("New container from \(reference)")
                        .accessibilityIdentifier("images-run")
                        .padding(.bottom, CastleSpace.xs)
                }
                // OrbStack's image detail: Info, Terminal and Files.
                CastleTabBar(ImagesFeature.DetailTab.allCases.map { .init($0.title, symbol: $0.symbol, id: "images-tab-\($0.id)") }, selection: store.detailTab.rawValue) {
                    store.send(.detailTabSelected(ImagesFeature.DetailTab(rawValue: $0) ?? .info))
                }
                .accessibilityIdentifier("images-tabs")
                .padding(.bottom, CastleSpace.xs)
                switch store.detailTab {
                case .terminal: terminal(row)
                case .files: files
                case .info: info(row)
                }
            }
            .padding(.bottom, CastleSpace.xl)
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-details")
    }

    /// The Files tab: the shared Files browser on a container of the image that is created and never started.
    @ViewBuilder private var files: some View {
        if let child = store.scope(state: \.files, action: \.files) {
            FilesView(store: child, idPrefix: "images-files").frame(minHeight: 360)
        } else {
            Text(ProgressWord.loading("files")).font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier("images-files-opening")
        }
    }

    /// The Terminal tab: a shell in a temporary container of the image (removed when the tab closes), drawn by DeskTerminal's pane.
    @ViewBuilder private func terminal(_ row: ImageRow) -> some View {
        if let opener = store.terminalOpener, let machine = store.machine {
            let reference = row.reference ?? row.image.id
            let rowID = row.id
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text("A temporary container of \(row.displayName); it is removed when you leave this tab.").font(.castle(.caption)).foregroundStyle(p.text2)
                    .accessibilityIdentifier("images-terminal-note")
                OwnedTerminalPane(title: row.displayName) { [store] size in
                    let id = try await opener.start(machine, reference)
                    await MainActor.run { _ = store.send(.scratchStarted(rowID, id)) }
                    return try await opener.exec(machine, id, size)
                }
                .id(rowID)
                .frame(minHeight: 300)
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card))
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("images-terminal")
        }
    }

    @ViewBuilder private func info(_ row: ImageRow) -> some View {
        let image = row.image
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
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
                            Text(index == 0 ? "Used by" : "").font(.castle(.caption)).foregroundStyle(p.text2).frame(width: 90, alignment: .leading)
                            Button { store.send(.showUserTapped(user.id)) } label: {
                                Text(user.name).font(.castle(.body)).foregroundStyle(p.accentInk).lineLimit(1).truncationMode(.middle)
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Show container \(user.name)").accessibilityIdentifier("images-container-\(user.name)")
                        }
                    }
                }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-info")
    }

    private func detail(_ term: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.m) {
            Text(term).font(.castle(.caption)).foregroundStyle(p.text2).frame(width: 90, alignment: .leading)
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
