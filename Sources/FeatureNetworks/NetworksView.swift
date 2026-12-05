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
            ConfirmDialog("Delete \(store.deleting?.name ?? "network")?", message: "Containers can no longer use it. This cannot be undone.", confirmTitle: "Delete", isDestructive: true, id: "networks-delete-confirm",
                          confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
        }
        .confirmOverlay(isPresented: store.confirmingPrune) {
            ConfirmDialog("Prune networks?", message: Self.pruneSentence(count: store.unused.count), confirmTitle: "Prune", isDestructive: true, id: "networks-prune-confirm",
                          confirm: { store.send(.pruneConfirmed) }, cancel: { store.send(.pruneCancelled) })
        }
        .sheet(item: $store.scope(state: \.create, action: \.create)) { CreateNetworkSheet(store: $0) }
        .background { shortcuts }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-networks")
        .onAppear { store.send(.onAppear) }
        .onChange(of: store.machine) { store.send(.machineChanged) }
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
        switch store.phase {
        case .idle, .loading:
            PageTitleRow("Networks")
            Text("Loading networks…").font(.castle(.body)).foregroundStyle(p.text2)
                .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier("networks-loading")
        case .noMachine:
            PageTitleRow("Networks")
            ResourceEmptyState(.networks, reason: .noMachine) { store.send(.openMachinesTapped) }
        case let .failed(error):
            PageTitleRow("Networks") { refreshButton }
            ErrorScreen(title: "Networks are not available", sentence: [error.message, error.recovery].compactMap { $0 }.joined(separator: ". "), id: "networks-error") { store.send(.refreshTapped) }
        case .loaded:
            if store.networks.isEmpty {
                PageTitleRow("Networks", subtitle: "0 networks") { newButton }
                ResourceEmptyState(.networks) { store.send(.newTapped) }
            } else {
                loaded
            }
        }
    }

    private var refreshButton: some View {
        Button { store.send(.refreshTapped) } label: { Image(systemName: "arrow.clockwise") }
            .buttonStyle(.castle(.secondary, size: .controlIcon)).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("networks-refresh")
    }

    private var newButton: some View {
        Button("New Network") { store.send(.newTapped) }.buttonStyle(.castle(.primary)).accessibilityIdentifier("networks-new")
    }

    private var loaded: some View {
        let shown = store.visibleNetworks
        let filtering = !store.filter.trimmingCharacters(in: .whitespaces).isEmpty
        return VStack(spacing: 0) {
            PageTitleRow("Networks", subtitle: Self.subtitle(total: store.networks.count, shown: shown.count, filtering: filtering)) {
                CastleField("Search", label: "Search networks", text: Binding(get: { store.filter }, set: { store.send(.filterChanged($0)) }), width: 180)
                    .focused($filterFocused)
                    .accessibilityIdentifier("networks-filter")
                refreshButton
                Button("Prune Unused…") { store.send(.pruneTapped) }.buttonStyle(.castle(.secondary)).disabled(store.isWorking || store.unused.isEmpty)
                    .help(store.unused.isEmpty ? "No network is unused" : "Remove the networks no container uses").accessibilityIdentifier("networks-prune")
                newButton
            }
            HStack(alignment: .top, spacing: CastleSpace.l) {
                CastleScroll {
                    VStack(alignment: .leading, spacing: CastleSpace.s) {
                        if let notice = store.notice { noticeBox(notice) }
                        if shown.isEmpty {
                            QuietNote("No networks match \u{201C}\(store.filter)\u{201D}").accessibilityIdentifier("networks-no-match")
                        } else {
                            VStack(spacing: CastleSpace.xs) {
                                ForEach(shown) { network in
                                    ListRow(network.name, subtitle: Self.rowLine(network), symbol: "point.3.connected.trianglepath.dotted", selected: store.selection == network.id,
                                            trailing: { if network.isBuiltIn { Badge("Built-in") } }) { store.send(.select(network.id)) }
                                        .accessibilityIdentifier("networks-row-\(network.name)")
                                }
                            }
                            .accessibilityElement(children: .contain).accessibilityIdentifier("networks-list")
                        }
                    }
                    .padding(.bottom, CastleSpace.xl)
                }
                if let network = store.selected {
                    NetworkDetailView(network: network, isWorking: store.isWorking, send: { store.send($0) })
                        .frame(width: 320)
                        .padding(.bottom, CastleSpace.xl)
                }
            }
            .padding(.horizontal, CastleSpace.pageMargin)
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

    static func rowLine(_ network: Network) -> String {
        let count = network.containers.count
        let attached = count == 0 ? "no containers" : count == 1 ? "1 container" : "\(count) containers"
        return [network.driver, network.subnet ?? "no subnet", attached].joined(separator: " · ")
    }
}
