import CastleDesign
import ComposableArchitecture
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

    /// The width of the list column.
    static let listWidth: CGFloat = 352

    public init(store: StoreOf<ContainersFeature>, hovered: String? = nil) {
        self.store = store
        self.hovered = hovered
    }

    public var body: some View {
        Group {
            if showsToolbar {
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
        .bind($store.isSearchFocused.sending(\.searchFocusChanged), to: $searchFocused)
        .onChange(of: store.machine) { store.send(.machineChanged) }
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
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    // MARK: List column

    private var listColumn: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow("Containers", subtitle: store.subtitle) {
                Button { store.send(.refresh) } label: { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.castle(.plain, size: .icon)).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("containers-refresh")
            }
            if showsToolbar {
                HStack(spacing: CastleSpace.s) {
                    HStack(spacing: CastleSpace.xs) {
                        Image(systemName: "magnifyingglass").font(.castle(.body)).foregroundStyle(p.text3).accessibilityHidden(true)
                        CastleField("Search", label: "Search containers", text: $store.search.sending(\.searchChanged))
                            .focused($searchFocused)
                            .accessibilityIdentifier("containers-search")
                    }
                    filterMenu
                }
                .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.s)
            }
            listBody.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
    }

    private var showsToolbar: Bool { store.machine != nil && store.error == nil && !store.containers.isEmpty }

    @ViewBuilder private var filterMenu: some View {
        let label = IconLabel(store.filter.title, symbol: "line.3.horizontal.decrease")
        if isStatic {
            Button {} label: { label }.buttonStyle(.castle(.secondary, size: .small)).fixedSize().accessibilityIdentifier("containers-filter")
        } else {
            Menu {
                ForEach(ContainersFilter.allCases, id: \.self) { filter in
                    Button { store.send(.filterChanged(filter)) } label: {
                        if filter == store.filter { Label(filter.title, systemImage: "checkmark") } else { Text(filter.title) }
                    }
                }
            } label: { label }
                .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Show \(store.filter.title)")
                .accessibilityIdentifier("containers-filter")
        }
    }

    @ViewBuilder private var listBody: some View {
        if store.machine == nil, let error = store.machinesError {
            if error.code == .colimaNotInstalled {
                EmptyListView(title: error.message, sentence: error.recovery ?? "", button: "Try Again") { store.send(.refresh) }
                    .accessibilityIdentifier("containers-no-colima")
            } else {
                ErrorScreen(title: "Could not read the machines", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: " "),
                            id: "containers-machines-error") { store.send(.refresh) }
            }
        } else if store.machine == nil {
            EmptyListView(title: "No machine", sentence: "Choose a machine in the title row to see its containers.")
                .accessibilityIdentifier("containers-no-machine")
        } else if store.machineStopped && store.machineStopping {
            EmptyListView(title: "Stopping…", sentence: "\(store.machine ?? "The machine") is shutting down. Its containers show again when it is started.", button: "Open Machines") {
                store.send(.openMachinesTapped)
            }
            .accessibilityIdentifier("containers-machine-stopping")
        } else if store.machineStopped {
            EmptyListView(title: "Machine is stopped", sentence: "Start \(store.machine ?? "the machine") to see its containers.", button: "Open Machines") {
                store.send(.openMachinesTapped)
            }
            .accessibilityIdentifier("containers-machine-stopped")
        } else if let error = store.error {
            ErrorScreen(title: "Could not load containers", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: " "), id: "containers-error") { store.send(.refresh) }
        } else if !store.hasLoaded {
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                QuietNote("Loading containers…").fixedSize()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("containers-loading")
        } else if store.containers.isEmpty {
            let variant = store.emptyVariant
            let words = ContainersListModel.emptyWords(machine: store.machine ?? "", variant)
            if case .notTarget = variant {
                EmptyListView(title: words.title, sentence: words.line, button: "Use \(store.machine ?? "") for docker") { store.send(.useForDockerTapped) }
                    .accessibilityIdentifier("containers-empty-not-target")
            } else {
                EmptyListView(title: words.title, sentence: words.line)
                    .accessibilityIdentifier("containers-empty")
            }
        } else {
            rows
        }
    }

    private var rows: some View {
        let content = store.content
        return CastleScroll {
            // Lazy: a machine with hundreds of containers draws only the rows on screen. Rows touch (pitch 48, spacing 0).
            LazyVStack(alignment: .leading, spacing: 0) {
                if content.isEmpty {
                    QuietNote(store.search.isEmpty ? "No container is running." : "No container matches “\(store.search)”.")
                        .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.m)
                        .accessibilityIdentifier("containers-no-match")
                }
                ForEach(content.projects) { project in
                    let open = !store.collapsed.contains(project.name)
                    GroupRowView(project: store.state.project(project.name) ?? project, open: open, selected: store.selection == .group(project.name), forceHover: hovered == project.name) { store.send($0) }
                    if open {
                        ForEach(project.containers) { container in
                            row(container, in: project)
                        }
                    }
                }
                if !content.loose.isEmpty && !content.projects.isEmpty {
                    SectionHeader("Other containers", count: content.loose.count)
                }
                ForEach(content.loose) { container in row(container) }
            }
            .padding(.horizontal, OutlineRowMetrics.inset).padding(.bottom, CastleSpace.l)
        }
        .accessibilityIdentifier("containers-list")
    }

    private func row(_ container: Container, in project: ComposeProject? = nil) -> some View {
        ContainerRowView(container: container, selected: store.selection == .container(container.id), busy: store.busy[container.id],
                         forceHover: hovered == container.id, level: project == nil ? 0 : 1,
                         title: project.map { ContainersListModel.groupRowName(container, in: $0) }) { store.send($0) }
    }

    // MARK: Detail column

    @ViewBuilder private var detailColumn: some View {
        if let detail = store.scope(state: \.detail, action: \.detail) {
            let container: Container? = if case .container(let id) = store.selection { store.state.container(id) } else { nil }
            DetailView(store: detail, container: container)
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
