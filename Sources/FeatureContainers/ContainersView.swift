import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import SwiftUI

/// The Containers page: the list column (title row with search and filter, groups, loose containers) and the detail column.
public struct ContainersView: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @Bindable var store: StoreOf<ContainersFeature>
    /// Draws one row (by container id or project name) with the hover look, for snapshots.
    let hovered: String?
    @FocusState private var searchFocused: Bool
    @State private var listHeight: CGFloat = 0

    /// The width of the list column.
    static let listWidth: CGFloat = 352

    @Environment(\.detailWindow) private var detailWindow

    public init(store: StoreOf<ContainersFeature>, hovered: String? = nil) {
        self.store = store
        self.hovered = hovered
    }

    public var body: some View {
        Group {
            if detailWindow, showsToolbar {
                // An item's own window (Open in New Window, parity C11): the detail alone.
                detailColumn.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if showsToolbar {
                HStack(spacing: 0) {
                    listColumn.frame(width: Self.listWidth)
                    Rectangle().fill(p.sep).frame(width: 0.5)
                    detailColumn.frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            } else {
                // Loading, empty, stopped machine, no machine, error: one message across the page.
                listColumn
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(p.page)
        // OrbStack's one toolbar row: title and "default ▾ · 14 running", Sort & Filter and Refresh over the list, New, the tabs, Open in New Window.
        .pageToolbar("Containers", subtitle: toolbarSubtitle, resource: "containers", tabs: detailTabs, newItemWindow: store.detail != nil,
                     listButtons: { if showsToolbar { filterMenu }; refreshButton }, new: { newButton }, actions: { filesMenu })
        .background { shortcuts }
        .focusable()
        .focusEffectDisabled()
        .onKeyPress(.upArrow) { store.send(.moveSelection(-1)); return .handled }
        .onKeyPress(.downArrow) { store.send(.moveSelection(1)); return .handled }
        .confirmOverlay(isPresented: store.deleteTarget != nil) {
            if let target = store.deleteTarget {
                ConfirmDialog(target.title, message: target.message, confirmTitle: "Delete", isDestructive: true, id: "containers-delete-confirm",
                              confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
            }
        }
        .toast(store.toast)
        .sheet(item: $store.scope(state: \.newContainer, action: \.newContainer)) { NewContainerSheet(store: $0) }
        .bind($store.isSearchFocused.sending(\.searchFocusChanged), to: $searchFocused)
        .onChange(of: store.machine) { store.send(.machineChanged) }
        .onChange(of: store.engine) { old, _ in store.send(.engineChanged(from: old)) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-containers")
        .onAppear { store.send(.onAppear); store.send(.eventsStarted) }
        .onDisappear { store.send(.eventsStopped) }
    }

    /// Command-F and Command-Delete while the page shows (buttons nobody sees take the keys).
    private var shortcuts: some View {
        ZStack {
            Button("") { store.send(.findTapped) }.keyboardShortcut("f", modifiers: .command)
            Button("") { store.send(.deleteSelectedTapped) }.keyboardShortcut(.delete, modifiers: .command)
            Button("") { store.send(.deleteImmediatelyTapped) }.keyboardShortcut(.delete, modifiers: [.command, .option])
            // Esc clears the selection (the detail has no close button), as a click on the list's empty space does.
            if store.selection != nil, store.deleteTarget == nil, store.newContainer == nil {
                Button("") { store.send(.selected(nil)) }.keyboardShortcut(.cancelAction)
            }
            // ⌘A selects every row, except while the search is typed in (there it selects the search's text).
            Button("") { store.send(.selectAllTapped) }.keyboardShortcut("a", modifiers: .command).disabled(store.isSearchFocused || !showsToolbar)
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    // MARK: List column

    private var listColumn: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Whose containers these are, readable by id for the smoke ("default · 14 running"); the toolbar row shows "default ▾ · 14 running".
            Color.clear.frame(width: 1, height: 1)
                .accessibilityElement().accessibilityLabel(shownSubtitle ?? "").accessibilityValue(shownSubtitle ?? "")
                .accessibilityIdentifier("containers-subtitle")
            if showsToolbar {
                HStack(spacing: CastleSpace.s) {
                    HStack(spacing: CastleSpace.xs) {
                        Image(systemName: "magnifyingglass").font(.castle(.body)).foregroundStyle(p.text3).accessibilityHidden(true)
                        CastleField("Search", label: "Search containers", text: $store.search.sending(\.searchChanged))
                            .focused($searchFocused)
                            .accessibilityIdentifier("containers-search")
                    }
                }
                .padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.s - 1).padding(.bottom, CastleSpace.s)
            }
            listBody.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
    }

    /// "default · 14 running", but nothing while the engine is off (no "0 running" over "default is stopped").
    private var shownSubtitle: String? { store.state.engineOffKind == nil ? store.subtitle : nil }

    /// The toolbar's subtitle after the machine picker: "14 running" (the picker says whose).
    private var toolbarSubtitle: String? {
        guard store.state.engineOffKind == nil, store.hasLoaded, store.error == nil else { return nil }
        return ContainersListModel.subtitle(store.containers)
    }

    /// The selected item's tabs (a project: Info and Logs), centred over the detail column.
    private var detailTabs: ToolbarTabs? {
        guard showsToolbar, let detail = store.detail else { return nil }
        let tabs = detail.tabs
        guard tabs.count > 1 else { return nil }
        return ToolbarTabs(tabs.map { .init($0.title, id: "containers-tab-\($0.rawValue)") }, selection: tabs.firstIndex(of: detail.tab) ?? 0,
                           id: "containers-tabs") { store.send(.detail(.tabSelected(tabs[$0]))) }
    }

    /// The Files tab's ⋯ menu (Copy Path, Download, Open in Terminal) at the toolbar's trailing end while that tab shows.
    @ViewBuilder private var filesMenu: some View {
        if showsToolbar, store.detail?.tab == .files, let files = store.scope(state: \.detail?.files, action: \.detail.files) {
            FilesMoreMenu(store: files)
        }
    }

    private var newButton: some View {
        Button { store.send(.newContainerTapped(image: nil)) } label: { Image(systemName: "plus") }
            .buttonStyle(ToolbarIconButtonStyle()).help("New Container (⌘N)").accessibilityLabel("New Container")
            .accessibilityIdentifier("containers-new").disabled(store.machine == nil || store.state.engineOffKind != nil)
    }

    private var refreshButton: some View {
        Button { store.send(.refresh) } label: { Image(systemName: "arrow.clockwise") }
            .buttonStyle(ToolbarIconButtonStyle()).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("containers-refresh")
    }

    private var showsToolbar: Bool { store.machine != nil && store.error == nil && !store.containers.isEmpty && store.state.engineOffKind == nil }

    /// Sort & Filter (the reference's one menu): Sort By Name, Status, Created; Show All, Running, Stopped.
    @ViewBuilder private var filterMenu: some View {
        let label = ToolbarMenuLabel(store.filter == .all ? "line.3.horizontal.decrease.circle" : "line.3.horizontal.decrease.circle.fill")
        if isStatic {
            Button {} label: { label }.buttonStyle(ToolbarIconButtonStyle(menu: true)).accessibilityIdentifier("containers-filter")
        } else {
            Menu {
                Section("Sort By") {
                    ForEach(ContainersSort.allCases, id: \.self) { sort in
                        Button { store.send(.sortChanged(sort)) } label: {
                            if sort == store.sort { Label(sort.title, systemImage: "checkmark") } else { Text(sort.title) }
                        }
                    }
                }
                Section("Show") {
                    ForEach(ContainersFilter.allCases, id: \.self) { filter in
                        Button { store.send(.filterChanged(filter)) } label: {
                            if filter == store.filter { Label(filter.title, systemImage: "checkmark") } else { Text(filter.title) }
                        }
                    }
                }
            } label: { label }
                .menuStyle(.button).buttonStyle(ToolbarIconButtonStyle(menu: true)).menuIndicator(.hidden).fixedSize()
                .help("Sort & Filter")
                .accessibilityLabel("Sort & Filter")
                .accessibilityValue("Show \(store.filter.title), sort by \(store.sort.title)")
                .accessibilityIdentifier("containers-filter")
        }
    }

    @ViewBuilder private var listBody: some View {
        if let kind = store.state.engineOffKind, case .starting = kind, store.engine.isRunning, let starting = store.dockerStarting, let base = starting.elapsedBefore, !isStatic {
            // Docker coming up after a start: the starting state keeps counting the start's time until the list comes.
            TimelineView(.periodic(from: starting.since, by: 1)) { context in
                engineOff(.starting(machine: store.machine ?? "", step: ContainersListModel.dockerStartingStep,
                                    elapsed: ElapsedText.format(base + context.date.timeIntervalSince(starting.since))))
            }
        } else if let kind = store.state.engineOffKind {
            engineOff(kind)
        } else if store.machine == nil, let error = store.machinesError {
            ErrorScreen(title: "Could not read the machines", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: " "),
                        id: "containers-machines-error") { store.send(.refresh) }
        } else if store.machine == nil {
            // The shell has not read the machines yet: show nothing rather than a state that is about to change.
            Color.clear.accessibilityIdentifier("containers-waiting")
        } else if store.machineStopped && store.machineStopping {
            EmptyListView(symbol: "power", title: ProgressWord.busy(.stopping, store.machine ?? "the machine"),
                          line: "Its containers show again when it is started.", primary: ("Open Machines", { store.send(.openMachinesTapped) }),
                          id: "containers-machine-stopping")
        } else if let error = store.error, !store.state.errorIsQuiet {
            ErrorScreen(title: "Could not load containers", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: " "), id: "containers-error") { store.send(.refresh) }
        } else if !store.hasLoaded || store.error != nil {
            if store.loadingVisible {
                VStack(spacing: CastleSpace.m) {
                    IndeterminateMeter().frame(width: 160)
                    QuietNote(ProgressWord.loading("containers")).fixedSize()
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("containers-loading")
            } else {
                Color.clear
            }
        } else if store.containers.isEmpty {
            let variant = store.emptyVariant
            let machine = store.machine ?? ""
            let words = ContainersListModel.emptyWords(machine: machine, variant)
            if case .notTarget = variant {
                EmptyListView(symbol: "shippingbox", title: words.title, line: words.line,
                              primary: ("Use \(machine) for docker", { store.send(.useForDockerTapped) }),
                              secondary: ("New Container", { store.send(.newContainerTapped(image: nil)) }), id: "containers-empty-not-target")
            } else {
                // Docker Desktop is on this Mac: its containers, images and volumes can come over (D-042, parity C17): the contract's link,
                // `containers-empty-secondary`.
                EmptyListView(symbol: "shippingbox", title: words.title, line: words.line,
                              primary: ("New Container", { store.send(.newContainerTapped(image: nil)) }), secondary: migrateLink, id: "containers-empty")
                    .task { store.send(.emptyShown) }
            }
        } else {
            rows
        }
    }

    /// "Migrate from Docker Desktop…" under New Container while Docker Desktop is on this Mac (D-042, parity C17).
    private var migrateLink: (String, () -> Void)? {
        guard store.dockerDesktopFound else { return nil }
        let send: () -> Void = { store.send(.migrateTapped) }
        return ("Migrate from Docker Desktop…", send)
    }

    /// The one engine-off state of every page, centred, with Start (or Create) in place; the starting state keeps the layout.
    private func engineOff(_ kind: EngineOffKind) -> some View {
        EngineOffView(kind: kind, noun: "containers", idPrefix: "containers", caption: store.defaultMachineCaption,
                      onStart: { store.send(.engineOff(kind.isFailed ? .tryAgainTapped : .startTapped)) },
                      onCreateDefault: { store.send(.engineOff(.createDefaultTapped)) },
                      onCustomize: { store.send(.engineOff(.customizeTapped)) },
                      onOpenMachines: { store.send(.engineOff(.openMachinesTapped)) },
                      onShowOther: { if case let .stopped(_, other?) = kind { store.send(.engineOff(.showOtherTapped(other))) } },
                      onCheckAgain: { store.send(.engineOff(.checkAgainTapped)) })
    }

    private var rows: some View {
        let content = store.content
        return CastleScroll {
            // Lazy: a machine with hundreds of containers draws only the rows on screen. Rows touch (pitch 48, spacing 0).
            LazyVStack(alignment: .leading, spacing: 0) {
                if content.isEmpty {
                    QuietNote(store.search.isEmpty ? (store.filter == .stopped ? "No container is stopped." : "No container is running.")
                                                   : "No container matches “\(store.search)”.")
                        .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.m)
                        .accessibilityIdentifier("containers-no-match")
                }
                ForEach(content.projects) { project in projectRows(project, inactive: false) }
                if !content.loose.isEmpty && !content.projects.isEmpty {
                    SectionHeader("Other containers", count: content.loose.count)
                }
                ForEach(content.loose) { container in row(container) }
                // Owner's last notes (T2): the inactive rows under one header at the end, folded at first.
                if content.inactiveCount > 0 {
                    if content.activeIsEmpty && store.filter == .all {
                        InactiveFoldNoneActive(store.search.isEmpty ? ContainersListModel.noneActiveText : "No running container matches “\(store.search)”.",
                                               resource: "containers")
                    }
                    InactiveFoldHeader(ContainersListModel.inactiveTitle, count: content.inactiveCount, open: store.state.inactiveShown,
                                       forced: store.state.inactiveForced, resource: "containers") { store.send(.inactiveFoldToggled) }
                    if store.state.inactiveShown {
                        ForEach(content.inactiveProjects) { project in projectRows(project, inactive: true) }
                        ForEach(content.inactiveLoose) { container in row(container) }
                    }
                }
            }
            .padding(.horizontal, OutlineRowMetrics.inset).padding(.bottom, CastleSpace.l)
            .clearsSelectionBelowRows()
        }
        .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { listHeight = $0 }
        .environment(\.listViewportHeight, listHeight)
        .environment(\.clearSelection, store.selection == nil ? nil : { store.send(.selected(nil)) })
        .accessibilityIdentifier("containers-list")
        .overlay(alignment: .bottomTrailing) {
            // A click on the list's empty space clears the selection (as Esc does); this element is that click for Accessibility.
            if store.selection != nil {
                Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Clear selection")
                    .accessibilityAddTraits(.isButton).accessibilityAction { store.send(.selected(nil)) }
                    .accessibilityIdentifier("containers-clear-selection")
            }
        }
    }

    @ViewBuilder private func projectRows(_ project: ComposeProject, inactive: Bool) -> some View {
        let open = ContainersListModel.isOpen(project.name, inactive: inactive, collapsed: store.collapsed)
        GroupRowView(project: store.state.project(project.name) ?? project, open: open, selected: store.state.isSelected(.group(project.name)), forceHover: hovered == project.name) { store.send($0) }
        if open {
            ForEach(project.containers) { container in
                row(container, in: project)
            }
        }
    }

    private func row(_ container: Container, in project: ComposeProject? = nil) -> some View {
        ContainerRowView(container: container, selected: store.state.isSelected(.container(container.id)), busy: store.busy[container.id],
                         forceHover: hovered == container.id, level: project == nil ? 0 : 1,
                         title: project.map { ContainersListModel.groupRowName(container, in: $0) }) { store.send($0) }
    }

    // MARK: Detail column

    @ViewBuilder private var detailColumn: some View {
        if let detail = store.scope(state: \.detail, action: \.detail) {
            let container: Container? = if case .container(let id) = store.selection { store.state.container(id) } else { nil }
            DetailView(store: detail, container: container)
        } else if !store.selectedRows.isEmpty {
            QuietNote(ContainersListModel.multiSelectionText(store.selectedRows))
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(CastleSpace.xl)
                .accessibilityIdentifier("containers-detail-multi")
        } else if let removed = store.removedName {
            QuietNote("\(removed) was removed.")
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(CastleSpace.xl)
                .accessibilityIdentifier("containers-removed")
        } else {
            QuietNote(store.hasLoaded && !store.containers.isEmpty ? "Select a container or a project to see its details." : "")
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(CastleSpace.xl)
                .accessibilityIdentifier("containers-detail-empty")
        }
    }
}

extension ContainersFeature.State {
    /// The engine-off state to show instead of the list, if any. From the shell's engine state; when the shell has not said (`unknown`),
    /// from the page's own reads (Colima missing, the list saying the machine is not running).
    var engineOffKind: EngineOffKind? {
        switch engine {
        case .noColima: return .noColima
        case .noMachine: return .noMachine
        case let .stopped(machine, other) where machine == self.machine: return .stopped(machine: machine, otherRunning: other)
        case let .starting(machine, progress) where machine == self.machine:
            // Restarting for Kubernetes: one calm line naming why, the steps in full on Machines (T3).
            if let headline = progress.restartHeadline {
                return .restarting(machine: machine, headline: headline, step: progress.currentWords, elapsed: ElapsedText.format(progress.elapsed), note: progress.restartNote)
            }
            return .starting(machine: machine, step: progress.current?.step.runningTitle, elapsed: ElapsedText.format(progress.elapsed))
        case let .creating(machine, progress) where machine == self.machine:
            return .creating(machine: machine, step: progress.current?.step.runningTitle, elapsed: ElapsedText.format(progress.elapsed))
        case let .startFailed(machine, progress) where machine == self.machine:
            return .failed(machine: machine, message: progress.error?.message ?? "Colima stopped before Docker was ready.")
        default: break
        }
        if machine == nil, machinesError?.code == .colimaNotInstalled { return .noColima }
        // Colima says running, Docker has not answered since the start: still starting, never a blank page (T12).
        if let machine, let starting = dockerStarting, engine == .running(machine: machine), !(hasLoaded && error == nil) {
            return .starting(machine: machine, step: ContainersListModel.dockerStartingStep, elapsed: starting.elapsedBefore.map(ElapsedText.format))
        }
        // The page's own "not running" read speaks only once the shell has said something (it is the faster witness of a stop under a
        // running engine). While the shell says `.unknown` (before its first read, or while start on open is deciding) it shows nothing:
        // start on open may be about to start this machine (T12, no stopped frame).
        // Colima must say stopped too: right after a start it says running while Docker is still coming up.
        if let machine, machineStopped, !machineStopping, engine != .unknown, machineStatusSeen == .stopped || machineStatusSeen == .error {
            return .stopped(machine: machine, otherRunning: nil)
        }
        return nil
    }

    /// Docker not answering while the engine is not running (or the shell has not said) is the engine-off state's to tell, not an error.
    var errorIsQuiet: Bool {
        guard let error else { return false }
        // The shell has not said yet: a stopped or unreachable engine is not an error to show, the shell's answer comes next.
        if engine == .unknown { return error.code == .dockerUnreachable || error.code == .machineNotRunning }
        // "Not running" while Colima has not said stopped (Docker still coming up after a start): wait for the list, no error screen.
        if error.code == .machineNotRunning { return !(machineStatusSeen == .stopped || machineStatusSeen == .error) }
        guard error.code == .dockerUnreachable else { return false }
        if case .running = engine { return false }
        return true
    }
}

extension EngineOffKind {
    var isFailed: Bool { if case .failed = self { true } else { false } }
}
