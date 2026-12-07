import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import SwiftUI

/// The Volumes page view. `autoload: false` draws the state it is given without reading the fake world (snapshots of loading, error and so on).
public struct VolumesView: View {
    @Bindable var store: StoreOf<VolumesFeature>
    let autoload: Bool
    @Environment(\.palette) private var p
    @FocusState private var searchFocused: Bool

    public init(store: StoreOf<VolumesFeature>, autoload: Bool = true) {
        self.store = store
        self.autoload = autoload
    }

    public var body: some View {
        Group {
            if EngineUnavailable.showsEngineOff(store.engine, hasAnswer: store.hasAnswer) {
                // The one engine-off state (T12), whatever the list did last; nothing while the shell does not know yet.
                EngineOffPage(engine: store.engine, noun: "volumes", idPrefix: "volumes") { store.send(.engineOff($0)) }
                    .pageToolbar("Volumes", subtitle: nil, resource: "volumes")
            } else if let wait = store.dockerWait, !store.hasAnswer {
                // T12: Colima runs and Docker does not answer yet: the starting state stays (never blank, never Loading).
                DockerWaitPage(wait: wait, noun: "volumes", idPrefix: "volumes")
                    .pageToolbar("Volumes", subtitle: nil, resource: "volumes")
            } else if listing {
                listAndDetail
            } else {
                content
                    .pageToolbar("Volumes", subtitle: store.subtitle, resource: "volumes", listButtons: { toolbar }, new: { newButton })
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .confirmOverlay(isPresented: store.dialog != nil) { dialogView }
        .toast(store.toast)
        .sheet(item: $store.scope(state: \.create, action: \.create)) { sheetStore in
            NewVolumeSheet(store: sheetStore)
        }
        .background { shortcuts }
        .bind($store.searchFocused.sending(\.setSearchFocused), to: $searchFocused)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-volumes")
        .onAppear { if autoload { store.send(.onAppear); store.send(.eventsStarted) } }
        .onDisappear { store.send(.eventsStopped) }
        // The events follow the machine the page shows.
        .onChange(of: store.selectedMachine) { if autoload { store.send(.eventsStarted) } }
        .onChange(of: store.engine) { if autoload { store.send(.engineChanged) } }
    }

    // MARK: Toolbar

    private var listing: Bool { store.status == .loaded && !store.volumes.isEmpty }

    /// Prune and New, as icons in the list column's title row (the column is 352 wide).
    /// Refresh and Prune as icon buttons over the list column, in the window's toolbar row.
    private var toolbar: some View {
        let loaded = store.status == .loaded
        return HStack(spacing: 0) {
            Button { store.send(.menuCommand(VolumesCommands.refresh)) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(ToolbarIconButtonStyle())
                .disabled(store.machine == nil)
                .help("Refresh (⌘R)")
                .accessibilityLabel("Refresh")
                .accessibilityIdentifier("volumes-refresh")
            Button { store.send(.pruneTapped) } label: { Image(systemName: "trash.slash") }
                .buttonStyle(ToolbarIconButtonStyle())
                .disabled(!loaded || store.unused.isEmpty)
                .help(loaded && store.unused.isEmpty ? "No volume is unused" : "Prune Unused… (⇧⌘K)")
                .accessibilityLabel("Prune Unused…")
                .accessibilityIdentifier("volumes-prune")
        }
    }

    /// New Volume at the New button's place (the start of the detail column).
    private var newButton: some View {
        Button { store.send(.newVolumeTapped) } label: { Image(systemName: "plus") }
            .buttonStyle(ToolbarIconButtonStyle())
            .disabled(store.status != .loaded)
            .help("New Volume (⌘N)")
            .accessibilityLabel("New Volume")
            .accessibilityIdentifier("volumes-new")
    }

    /// The Files tab's ⋯ menu (Copy Path, Download) at the toolbar's trailing end while that tab shows.
    @ViewBuilder private var filesMenu: some View {
        if store.detailTab == .files, let files = store.scope(state: \.files, action: \.files) {
            FilesMoreMenu(store: files, idPrefix: "volumes-files", terminal: false)
        }
    }

    private var detailTabs: ToolbarTabs {
        let tabs = VolumesFeature.DetailTab.allCases
        return ToolbarTabs(tabs.map { .init($0.title, id: "volumes-tab-\($0.id)") }, selection: tabs.firstIndex(of: store.detailTab) ?? 0, id: "volumes-tabs") {
            store.send(.detailTabSelected(tabs[$0]))
        }
    }

    private var searchRow: some View {
        HStack(spacing: CastleSpace.xs) {
            Image(systemName: "magnifyingglass").font(.castle(.body)).foregroundStyle(p.text3).accessibilityHidden(true)
            CastleField("Search", label: "Search volumes", text: $store.query.sending(\.queryChanged))
                .focused($searchFocused)
                .accessibilityIdentifier("volumes-search")
            sortMenu
        }
    }

    /// The Sort menu (OrbStack's list header has one; the same menu as the Images page).
    private var sortMenu: some View {
        Menu {
            ForEach(VolumeSort.allCases, id: \.self) { field in
                Button { store.send(.sortTapped(field)) } label: {
                    if field == store.sort { Label("\(field.title) \(store.ascending ? "↑" : "↓")", systemImage: "checkmark") } else { Text(field.title) }
                }
                .accessibilityIdentifier("volumes-sort-\(field.rawValue)")
            }
        } label: { IconLabel(store.sort.title, symbol: "arrow.up.arrow.down") }
            .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("Sort by \(store.sort.title)")
            .accessibilityValue(store.sort.title)
            .accessibilityIdentifier("volumes-sort")
    }

    // MARK: Body by state

    @ViewBuilder private var content: some View {
        switch store.status {
        case .idle:
            // Nothing to say yet; the mark lets a flow guard against this blank (`expect_never volumes-blank`, T12).
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityElement().accessibilityIdentifier("volumes-blank")
        case .loading:
            DelayedLoading(noun: "volumes", id: "volumes-loading")
        case let .failed(error):
            ErrorScreen(title: "Volumes are not available", sentence: error.message + (error.recovery.map { ". \($0)" } ?? ""), details: "\(error.code.rawValue): \(error.message)",
                        id: "volumes-error") { store.send(.retryTapped) }
        case .loaded:
            if store.volumes.isEmpty {
                EmptyListView(symbol: "externaldrive", title: "No volumes", line: "A volume keeps a container's data after the container is gone.",
                              primary: ("New Volume", { store.send(.newVolumeTapped) }), id: "volumes-empty")
            }
        }
    }

    private var listAndDetail: some View {
        let inUse = store.visible.filter { !$0.usedBy.isEmpty }
        let unused = store.visible.filter { $0.usedBy.isEmpty }
        return ListDetailPage("Volumes", subtitle: store.subtitle, resource: "volumes", hasDetail: store.selected != nil, tabs: detailTabs,
                              controls: { toolbar }, new: { newButton }, actions: { filesMenu }, onClearSelection: { store.send(.closeDetailTapped) },
                              toolbar: { searchRow }, list: {
            if store.visible.isEmpty {
                EmptyListView(title: "No volume matches", sentence: "Nothing is named “\(store.query)”.", button: "Clear Search") { store.send(.clearQueryTapped) }
                    .accessibilityIdentifier("volumes-no-match")
            } else {
                CastleScroll {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        if !inUse.isEmpty {
                            SectionHeader("In Use", count: inUse.count)
                            ForEach(inUse) { volume in row(volume) }
                        }
                        // Owner's last notes (T2): the unused volumes folded under their header at the end.
                        if !unused.isEmpty {
                            if inUse.isEmpty { InactiveFoldNoneActive(store.inactiveForced ? "No volume in use matches." : "No volume is in use.", resource: "volumes") }
                            InactiveFoldHeader("Unused", count: unused.count, open: store.inactiveShown, forced: store.inactiveForced, resource: "volumes") {
                                store.send(.inactiveFoldToggled)
                            }
                            if store.inactiveShown { ForEach(unused) { volume in row(volume) } }
                        }
                    }
                    .padding(.horizontal, CastleSpace.s).padding(.bottom, CastleSpace.xl)
                    .clearsSelectionBelowRows()
                }
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("volumes-list")
            }
        }, detail: {
            if let volume = store.selected { detail(volume) }
        })
    }

    private func row(_ volume: Volume) -> some View {
        let users = volume.usedBy
        let isSelected = store.selection == volume.id
        return HStack(spacing: CastleSpace.xs) {
            // One fact under the name, as OrbStack: the size (driver and users are in the detail; the In Use / Unused sections say the rest).
            ListRow(volume.name, subtitle: Self.rowLine(volume), symbol: "externaldrive", selected: isSelected, middleTruncation: true,
                    action: { store.send(.rowTapped(volume.id)) })
            .help(volume.name)
            .accessibilityIdentifier("volumes-row-\(volume.name)")
            Button { store.send(.deleteTapped(volume.id)) } label: { Image(systemName: "trash").font(.castle(.body)).foregroundStyle(users.isEmpty ? p.text2 : p.text3.opacity(0.5)) }
                .buttonStyle(.castle(.plain, size: .icon))
                .help(users.isEmpty ? "Delete \(volume.name)" : "\(volume.name) is in use")
                .accessibilityLabel("Delete \(volume.name)")
                .accessibilityIdentifier("volumes-delete-\(volume.name)")
        }
    }

    /// The row's one fact: the size ("1.2 GB"), "Size unknown" before Docker measured it.
    static func rowLine(_ volume: Volume) -> String {
        volume.sizeBytes.map { PlainSize.disk($0) } ?? "Size unknown"
    }

    // MARK: Detail panel

    /// The selected volume under the toolbar row: the chosen tab (the tabs are in the toolbar; no title row, no close button: Esc or a click
    /// on the list's empty space clears the selection). Files fills the column; Info keeps the page margins.
    private func detail(_ volume: Volume) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if store.detailTab == .files {
                if let child = store.scope(state: \.files, action: \.files) {
                    FilesView(store: child, idPrefix: "volumes-files", terminal: false)
                } else {
                    Text(ProgressWord.loading("files")).font(.castle(.body)).foregroundStyle(p.text2).padding(CastleSpace.pageMargin)
                        .accessibilityIdentifier("volumes-files-opening")
                }
            } else {
                info(volume).padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.m)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("volumes-detail")
    }

    private func info(_ volume: Volume) -> some View {
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                FormGroup {
                    // The whole name first (the toolbar has no title): a long name wraps here instead of being cut.
                    FormRow("Name", labelWidth: 90) {
                        Text(volume.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                            .accessibilityIdentifier("volumes-info-name")
                    }
                    FormRow("Driver", labelWidth: 90) { value(volume.driver) }
                    FormRow("Size", labelWidth: 90) { value(volume.sizeBytes.map { PlainSize.disk($0) } ?? "Unknown") }
                    FormRow("Created", labelWidth: 90) { value(volume.created.formatted(date: .abbreviated, time: .omitted)) }
                    FormRow("Mountpoint", divider: false, labelWidth: 90) {
                        HStack(spacing: CastleSpace.xs) {
                            Text(volume.mountpoint).font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                                .help(volume.mountpoint).accessibilityIdentifier("volumes-mountpoint")
                            CopyButton("Copy Mountpoint", symbol: "doc.on.doc", iconOnly: true, id: "volumes-copy-mountpoint", kind: .plain, size: .icon) {
                                store.send(.copyMountpointTapped)
                                return true
                            }
                        }
                    }
                }
                FormGroup("Used by") {
                    if volume.usedBy.isEmpty {
                        FormRow("No container", divider: false) { EmptyView() }.accessibilityIdentifier("volumes-used-none")
                    }
                    ForEach(Array(volume.usedBy.enumerated()), id: \.element) { index, name in
                        FormRow(name, divider: index < volume.usedBy.count - 1) {
                            Button("Show") { store.send(.showContainerTapped(name)) }.buttonStyle(.castle(.secondary, size: .small))
                                .accessibilityLabel("Show container \(name)").accessibilityIdentifier("volumes-container-\(name)")
                        }
                    }
                }
                if !volume.labels.isEmpty {
                    FormGroup("Labels") {
                        ForEach(Array(volume.labels.sorted(by: { $0.key < $1.key }).enumerated()), id: \.element.key) { index, label in
                            FormRow(label.key, detail: label.value, divider: index < volume.labels.count - 1) { EmptyView() }
                        }
                    }
                }
                Button { store.send(.deleteTapped(volume.id)) } label: { IconLabel("Delete Volume", symbol: "trash") }
                    .buttonStyle(.castle(.destructive))
                    .help(volume.usedBy.isEmpty ? "Delete this volume" : "A volume in use cannot be deleted")
                    .accessibilityIdentifier("volumes-delete")
            }
            .padding(.bottom, CastleSpace.xl)
            // Inside the scroll view: the detail column's id goes on the scroll view itself (it is the column's one element).
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("volumes-info")
        }
    }

    private func value(_ text: String) -> some View {
        Text(text).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
    }

    /// Keys only the page can carry: Refresh, and Delete selected (off while Search has the keyboard, so ⌘⌫ there still deletes text). Escape closes the panel.
    private var shortcuts: some View {
        Group {
            if !searchFocused, store.selection != nil {
                Button("Delete") { store.send(.menuCommand(VolumesCommands.delete)) }.keyboardShortcut(.delete, modifiers: .command).accessibilityIdentifier("volumes-delete-shortcut")
            }
            if store.selection != nil, store.dialog == nil {
                Button("Clear selection") { store.send(.closeDetailTapped) }.keyboardShortcut(.cancelAction).accessibilityIdentifier("volumes-escape")
            }
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    // MARK: Dialogs

    @ViewBuilder private var dialogView: some View {
        switch store.dialog {
        case let .confirmDelete(name):
            ConfirmDialog("Delete \(name)?", message: Sentences.cannotUndo(consequence: "Its data is deleted"), confirmTitle: "Delete", isDestructive: true, id: "volumes-delete-dialog",
                          confirm: { store.send(.confirmDeleteTapped) }, cancel: { store.send(.dialogDismissed) })
        case let .blocked(name, users):
            ConfirmDialog("\(name) is in use", message: "\(users.joined(separator: ", ")) uses it. Remove that container first, then delete the volume.", confirmTitle: "Show Container", cancelTitle: "OK",
                          id: "volumes-blocked-dialog", confirm: { store.send(.showContainerTapped(users[0])) }, cancel: { store.send(.dialogDismissed) })
        case let .confirmPrune(count, bytes):
            ConfirmDialog("Remove \(count) unused \(count == 1 ? "volume" : "volumes")?", message: "This frees \(PlainSize.disk(bytes)). Volumes that a container uses stay.", confirmTitle: "Remove", isDestructive: true,
                          id: "volumes-prune-dialog", confirm: { store.send(.confirmPruneTapped) }, cancel: { store.send(.dialogDismissed) })
        case nil:
            EmptyView()
        }
    }
}

/// The New Volume sheet.
public struct NewVolumeSheet: View {
    @Bindable var store: StoreOf<NewVolumeFeature>

    @Environment(\.palette) private var p

    public init(store: StoreOf<NewVolumeFeature>) { self.store = store }

    public var body: some View {
        SheetSurface(title: "New Volume", message: Self.message(machine: store.machine), content: {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                FormCard {
                    SheetFormRow("Name", divider: false) {
                        CastleField("my-data", label: "Name", text: $store.name.sending(\.nameChanged), width: 260)
                            .accessibilityIdentifier("volumes-new-name-field")
                    }
                    .accessibilityElement(children: .contain).accessibilityIdentifier("volumes-new-name")
                }
                if let line = store.importLine {
                    VStack(alignment: .leading, spacing: CastleSpace.xs) {
                        Meter(store.importProgress?.fraction ?? 0).accessibilityIdentifier("volumes-new-import-meter")
                        Text(line).font(.castle(.caption)).foregroundStyle(p.text2).monospacedDigit().accessibilityIdentifier("volumes-new-import-progress")
                    }
                }
                if let problem = store.problem {
                    ValidationMessage(problem).accessibilityIdentifier("volumes-new-problem")
                }
            }
        }, footer: {
            // OrbStack's foot: Import from File… beside Cancel and Create (a .tar archive's files go into the new volume).
            Button("Import from File…") { store.send(.importTapped) }.buttonStyle(.castle(.secondary))
                .disabled(!store.canCreate).help("Make the volume with the files of a .tar archive")
                .accessibilityIdentifier("volumes-new-import")
            Spacer()
            Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("volumes-new-cancel")
            Button("Create") { store.send(.createTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                .disabled(!store.canCreate).accessibilityIdentifier("volumes-new-create")
        })
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("volumes-new-sheet")
    }

    /// The line under the title (OrbStack's sheet explains what a volume is for).
    static func message(machine: String) -> String {
        "A volume keeps container data inside the machine \(machine), apart from any container, so it survives when the container is deleted."
    }
}
