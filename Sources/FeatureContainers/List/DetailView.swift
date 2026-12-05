import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The detail column: a head (name and state), the tab bar and the chosen tab.
struct DetailView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<DetailFeature>
    let container: Container?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            head
                .padding(.horizontal, CastleSpace.l).padding(.top, CastleSpace.l).padding(.bottom, CastleSpace.m)
            let tabs = store.tabs
            ContainersTabBar(titles: tabs.map(\.title), ids: tabs.map { "containers-tab-\($0.rawValue)" },
                             selection: tabs.firstIndex(of: store.tab) ?? 0) { store.send(.tabSelected(tabs[$0])) }
                .fixedSize()
                .frame(maxWidth: .infinity)
                .padding(.bottom, CastleSpace.s)
                .accessibilityIdentifier("containers-tabs")
            tab
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    @ViewBuilder private var head: some View {
        HStack(spacing: CastleSpace.s) {
            switch store.info.target {
            case .container:
                if let container {
                    RowTile(symbol: ContainersListModel.imageSymbol(container.image), selected: false)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(container.name).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
                        HStack(spacing: CastleSpace.xs) {
                            StatusDot(ContainersListModel.tone(container))
                            Text(ContainersListModel.stateWord(container)).font(.castle(.caption)).foregroundStyle(p.text2)
                        }
                    }
                }
            case .group(let project):
                RowTile(symbol: "square.stack.3d.up", selected: false)
                VStack(alignment: .leading, spacing: 1) {
                    Text(project.name).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1)
                    Text(ContainersListModel.groupSubtitle(project)).font(.castle(.caption)).foregroundStyle(p.text2)
                }
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("containers-detail-head")
    }

    @ViewBuilder private var tab: some View {
        switch store.tab {
        case .info:
            InfoView(store: store.scope(state: \.info, action: \.info), container: container)
        case .stats:
            if let child = store.scope(state: \.stats, action: \.stats) { StatsView(store: child) }
        case .logs:
            if let child = store.scope(state: \.logs, action: \.logs) { LogsView(store: child) }
        case .terminal:
            if let child = store.scope(state: \.terminal, action: \.terminal) { TerminalView(store: child) }
        case .files:
            if let child = store.scope(state: \.files, action: \.files) { FilesView(store: child) }
        }
    }
}
