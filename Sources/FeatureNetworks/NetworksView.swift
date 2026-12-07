import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Networks page view.
public struct NetworksView: View {
    @Bindable var store: StoreOf<NetworksFeature>
    @Environment(\.palette) private var p
    @FocusState private var filterFocused: Bool

    public init(store: StoreOf<NetworksFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack(spacing: 0) {
            content
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(p.page)
        .toast(store.toast)
        .confirmOverlay(isPresented: store.deleting != nil) {
            ConfirmDialog("Delete \(store.deleting?.name ?? "network")?", message: Sentences.cannotUndo(consequence: "Containers can no longer use it"), confirmTitle: "Delete", isDestructive: true, id: "networks-delete-confirm",
                          confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
        }
        .confirmOverlay(isPresented: store.blocked != nil) {
            let users = store.blocked?.containers.sorted() ?? []
            ConfirmDialog("\(store.blocked?.name ?? "Network") is in use", message: "\(users.joined(separator: ", ")) \(users.count == 1 ? "uses" : "use") it. Remove or disconnect \(users.count == 1 ? "that container" : "those containers") first, then delete the network.",
                          confirmTitle: users.count == 1 ? "Show Container" : "Show Containers", cancelTitle: "OK", id: "networks-blocked-dialog",
                          confirm: { store.send(.blockedShowContainerTapped) }, cancel: { store.send(.blockedDismissed) })
        }
        .confirmOverlay(isPresented: store.confirmingPrune) {
            ConfirmDialog("Prune networks?", message: Self.pruneSentence(count: store.unused.count), confirmTitle: "Prune", isDestructive: true, id: "networks-prune-confirm",
                          confirm: { store.send(.pruneConfirmed) }, cancel: { store.send(.pruneCancelled) })
        }
        .sheet(item: $store.scope(state: \.create, action: \.create)) { CreateNetworkSheet(store: $0) }
        .background { shortcuts }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-networks")
        .onAppear { store.send(.onAppear); store.send(.eventsStarted) }
        .onDisappear { store.send(.eventsStopped) }
        .onChange(of: store.machine) { store.send(.machineChanged); store.send(.eventsStarted) }
        .onChange(of: store.engine) { store.send(.engineChanged) }
    }

    /// Keys only the page can carry: Delete selected (off while Search has the keyboard, so ⌘⌫ there still deletes text) and Escape closes the panel.
    private var shortcuts: some View {
        Group {
            if !filterFocused, store.selection != nil {
                Button("Delete") { store.send(.deleteSelectedTapped) }.keyboardShortcut(.delete, modifiers: .command).accessibilityIdentifier("networks-delete-shortcut")
            }
            if store.selection != nil, store.deleting == nil, !store.confirmingPrune, store.create == nil {
                Button("Close panel") { store.send(.closeDetail) }.keyboardShortcut(.cancelAction).accessibilityIdentifier("networks-escape")
            }
        }
        .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
    }

    static func pruneSentence(count: Int) -> String {
        switch count {
        case 0: "No network is unused. Built-in networks and networks with containers stay."
        case 1: "One network has no containers and will be removed. Built-in networks stay."
        default: "\(count) networks have no containers and will be removed. Built-in networks stay."
        }
    }

    static func subtitle(total: Int, shown: Int, filtering: Bool) -> String {
        let noun = total == 1 ? "network" : "networks"
        return filtering ? "\(shown) of \(total) \(noun)" : "\(total) \(noun)"
    }

    @ViewBuilder private var content: some View {
        if EngineUnavailable.showsEngineOff(store.engine, hasAnswer: store.hasAnswer) {
            // The one engine-off state (T12), whatever the list did last; nothing while the shell does not know yet and the page has no answer.
            EngineOffPage(engine: store.engine, noun: "networks", idPrefix: "networks") { store.send(.engineOff($0)) }
                .pageToolbar("Networks", subtitle: nil, resource: "networks")
        } else if let wait = store.dockerWait, !store.hasAnswer {
            // T12: Colima runs and Docker does not answer yet: the starting state stays (never blank, never Loading).
            DockerWaitPage(wait: wait, noun: "networks", idPrefix: "networks")
                .pageToolbar("Networks", subtitle: nil, resource: "networks")
        } else {
            phaseContent
        }
    }

    @ViewBuilder private var phaseContent: some View {
        switch store.phase {
        case .idle:
            // Nothing to say yet; the mark lets a flow guard against this blank (`expect_never networks-blank`, T12).
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityElement().accessibilityIdentifier("networks-blank")
                .pageToolbar("Networks", subtitle: nil, resource: "networks")
        case .loading:
            DelayedLoading(noun: "networks", id: "networks-loading")
                .pageToolbar("Networks", subtitle: nil, resource: "networks")
        case let .failed(error):
            ErrorScreen(title: "Networks are not available", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: ". "),
                        details: "\(error.code.rawValue): \(error.message)", id: "networks-error") { store.send(.refreshTapped) }
                .pageToolbar("Networks", subtitle: nil, resource: "networks", listButtons: { refreshButton })
        case .loaded:
            if store.networks.isEmpty {
                EmptyListView(symbol: "point.3.connected.trianglepath.dotted", title: Self.emptyTitle, line: Self.emptyLine,
                              primary: ("New Network", { store.send(.newTapped) }), id: "networks-empty")
                    .pageToolbar("Networks", subtitle: "0 networks", resource: "networks", new: { newButton })
            } else {
                loaded
            }
        }
    }

    private var refreshButton: some View {
        Button { store.send(.refreshTapped) } label: { Image(systemName: "arrow.clockwise") }
            .buttonStyle(ToolbarIconButtonStyle()).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("networks-refresh")
    }

    private var newButton: some View {
        Button { store.send(.newTapped) } label: { Image(systemName: "plus") }
            .buttonStyle(ToolbarIconButtonStyle()).help("New Network (⌘N)").accessibilityLabel("New Network").accessibilityIdentifier("networks-new")
    }

    private var pruneButton: some View {
        Button { store.send(.pruneTapped) } label: { Image(systemName: "trash.slash") }
            .buttonStyle(ToolbarIconButtonStyle()).disabled(store.isWorking || store.unused.isEmpty)
            .help(store.unused.isEmpty ? "No network is unused" : "Prune Unused… (⇧⌘K)").accessibilityLabel("Prune Unused…").accessibilityIdentifier("networks-prune")
    }

    private var loaded: some View {
        let shown = store.visibleNetworks
        let filtering = !store.filter.trimmingCharacters(in: .whitespaces).isEmpty
        return ListDetailPage("Networks", subtitle: Self.subtitle(total: store.networks.count, shown: shown.count, filtering: filtering), resource: "networks", hasDetail: store.selected != nil,
                              controls: { HStack(spacing: 0) { refreshButton; pruneButton } }, new: { newButton },
                              onClearSelection: { store.send(.closeDetail) }, toolbar: {
            HStack(spacing: CastleSpace.xs) {
                Image(systemName: "magnifyingglass").font(.castle(.body)).foregroundStyle(p.text3).accessibilityHidden(true)
                CastleField("Search", label: "Search networks", text: Binding(get: { store.filter }, set: { store.send(.filterChanged($0)) }))
                    .focused($filterFocused)
                    .accessibilityIdentifier("networks-filter")
                sortMenu
            }
        }, list: {
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    if let notice = store.notice { noticeBox(notice).padding(.horizontal, CastleSpace.s) }
                    if shown.isEmpty {
                        QuietNote("No networks match \u{201C}\(store.filter)\u{201D}").padding(.horizontal, CastleSpace.pageMargin).accessibilityIdentifier("networks-no-match")
                    } else {
                        let active = shown.filter { !NetworksFeature.State.isUnused($0) }
                        let unused = shown.filter(NetworksFeature.State.isUnused)
                        LazyVStack(spacing: 2) {
                            ForEach(active) { network in networkRow(network) }
                            // Owner's last notes (T2): the networks with no container folded under their header at the end.
                            if !unused.isEmpty {
                                InactiveFoldHeader("Unused", count: unused.count, open: store.inactiveShown, forced: store.inactiveForced, resource: "networks") {
                                    store.send(.inactiveFoldToggled)
                                }
                                if store.inactiveShown { ForEach(unused) { network in networkRow(network) } }
                            }
                        }
                        .padding(.horizontal, CastleSpace.s)
                        .accessibilityElement(children: .contain).accessibilityIdentifier("networks-list")
                    }
                }
                .padding(.bottom, CastleSpace.xl)
                .clearsSelectionBelowRows()
            }
        }, detail: {
            if let network = store.selected {
                NetworkDetailView(network: network, isWorking: store.isWorking, send: { store.send($0) })
                    .padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.m)
            }
        })
    }

    /// The Sort menu (OrbStack's list header has one; the same menu as the Images page).
    private var sortMenu: some View {
        Menu {
            ForEach(NetworkSort.allCases, id: \.self) { field in
                Button { store.send(.sortTapped(field)) } label: {
                    if field == store.sort { Label("\(field.title) \(store.ascending ? "↑" : "↓")", systemImage: "checkmark") } else { Text(field.title) }
                }
                .accessibilityIdentifier("networks-sort-\(field.rawValue)")
            }
        } label: { IconLabel(store.sort.title, symbol: "arrow.up.arrow.down") }
            .menuStyle(.button).buttonStyle(.castle(.secondary, size: .small)).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("Sort by \(store.sort.title)")
            .accessibilityValue(store.sort.title)
            .accessibilityIdentifier("networks-sort")
    }

    private func networkRow(_ network: Network) -> some View {
        let inUse = !network.containers.isEmpty
        return HStack(spacing: CastleSpace.xs) {
            ListRow(network.name, subtitle: Self.rowLine(network), symbol: "point.3.connected.trianglepath.dotted", selected: store.selection == network.id, middleTruncation: true,
                    trailing: { if network.isBuiltIn { Badge("Built-in") } }) { store.send(.select(network.id)) }
                .accessibilityIdentifier("networks-row-\(network.name)")
                .overlay(alignment: .leading) {
                    // The row's one fact as its own element (the row combines its children): a flow reads the subnet here.
                    Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel(Self.rowLine(network)).accessibilityValue(Self.rowLine(network))
                        .accessibilityIdentifier("networks-row-\(network.name)-subtitle")
                }
            Button { store.send(.deleteTapped(network.id)) } label: { Image(systemName: "trash").font(.castle(.body)).foregroundStyle(inUse || network.isBuiltIn ? p.text3.opacity(0.5) : p.text2) }
                .buttonStyle(.castle(.plain, size: .icon)).disabled(network.isBuiltIn || store.isWorking)
                .help(network.isBuiltIn ? "Built-in networks cannot be deleted" : inUse ? "\(network.name) is in use" : "Delete \(network.name)")
                .accessibilityLabel("Delete \(network.name)").accessibilityIdentifier("networks-delete-\(network.name)")
        }
    }

    private func noticeBox(_ error: DeskError) -> some View {
        NoticeBox(tint: .orange) {
            HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
                Text([error.message, error.recovery].compactMap { $0 }.joined(separator: ". ")).font(.castle(.body)).foregroundStyle(p.text).frame(maxWidth: .infinity, alignment: .leading)
                Button("Dismiss") { store.send(.dismissNotice) }.buttonStyle(.castle(.plain)).accessibilityIdentifier("networks-notice-dismiss")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("networks-notice")
    }

    static let emptyTitle = "No networks"
    static let emptyLine = "Containers on the same network reach each other by name. Compose makes one for each project."

    /// The row's one fact, as OrbStack: the subnet; a network without one (host, none) says its driver. Driver and containers are in the detail.
    static func rowLine(_ network: Network) -> String {
        network.subnet ?? network.driver
    }
}
