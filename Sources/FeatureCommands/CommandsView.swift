import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Commands page view: groups of commands, each with a Copy button.
public struct CommandsView: View {
    @Bindable var store: StoreOf<CommandsFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<CommandsFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow("Commands", subtitle: subtitle)
            content
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-commands")
        .background {
            Button("Copy Docker Context Command") {
                if let item = store.groups.flatMap(\.items).first(where: { $0.id == "docker-context" }) { store.send(.copyTapped(id: item.id, command: item.command)) }
            }
            .keyboardShortcut("d", modifiers: [.command, .option]).opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
        }
        .task { store.send(.onAppear) }
        .onChange(of: store.selected) { _, name in store.send(.selectedMachineChanged(name)) }
    }

    private var subtitle: String? {
        guard let machine = store.machine, store.phase == .loaded else { return nil }
        return machine.status == .running ? "\(machine.name) · running" : "\(machine.name) · \(machine.status.rawValue)"
    }

    @ViewBuilder private var content: some View {
        switch store.phase {
        case .noMachine:
            EmptyListView(title: "No machine selected", sentence: "Choose a machine at the top of the window and its commands show here.")
                .accessibilityIdentifier("commands-no-machine")
        case .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Loading commands").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier("commands-loading")
        case let .failed(error):
            ErrorScreen(title: "Can't read the machine", sentence: Sentences.ended(error.message), details: error.recovery.map { "\(error.message). \($0)" } ?? error.message, id: "commands-error") {
                store.send(.retryTapped)
            }
        case .notInstalled:
            NotInstalledScreen(id: "commands-not-installed") { store.send(.retryTapped) }
        case .loaded:
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.xl) {
                    if let machine = store.machine, machine.status != .running {
                        NoticeBox(tint: .orange) { Text("\(machine.name) is \(machine.status.rawValue). Start it before you use the Docker or Kubernetes commands.") }
                            .accessibilityIdentifier("commands-stopped-note")
                    }
                    ForEach(store.groups) { group in
                        GroupView(store: store, group: group)
                    }
                }
                .frame(maxWidth: 720, alignment: .leading)
                .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xl)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}

private struct GroupView: View {
    let store: StoreOf<CommandsFeature>
    let group: CommandGroup
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: group.symbol).font(.system(size: CastleScale.callout)).foregroundStyle(p.text2)
                Text(group.title).font(.castle(.title, .semibold)).foregroundStyle(p.text)
            }
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
            Text(group.line).font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier("commands-group-\(group.id)-line")
            ForEach(group.items) { item in
                VStack(alignment: .leading, spacing: CastleSpace.xs) {
                    Text(item.name).font(.castle(.body, .semibold)).foregroundStyle(p.text)
                    Text(item.line).font(.castle(.body)).foregroundStyle(p.text2)
                    HStack(alignment: .top, spacing: CastleSpace.s) {
                        Text(item.command).font(.system(size: CastleScale.caption + 1, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, CastleSpace.s).padding(.vertical, CastleSpace.xs)
                            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(p.fill2))
                            .accessibilityIdentifier("commands-text-\(item.id)")
                        CopyButton("Copy", symbol: "doc.on.doc", id: "commands-copy-\(item.id)", kind: .secondary, size: .small, spoken: "Copy \(item.name)") {
                            store.send(.copyTapped(id: item.id, command: item.command))
                            return true
                        }
                        Spacer(minLength: 0)
                    }
                }
                .padding(.top, CastleSpace.s)
            }
        }
    }
}
