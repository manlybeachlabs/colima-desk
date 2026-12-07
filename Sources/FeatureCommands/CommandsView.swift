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
        // One toolbar row, as every other page: the title and "default ▾ · running" (the shell's picker) in the toolbar, no title row.
        content
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .pageToolbar("Commands", subtitle: subtitle, resource: "commands", subtitleID: "commands-subtitle", newItemWindow: false)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-commands")
        .task { store.send(.onAppear) }
        .onChange(of: store.selected) { _, name in store.send(.selectedMachineChanged(name)) }
    }

    /// After the shell's picker (which names the machine): "running", "stopped".
    private var subtitle: String? { CommandsFeature.subtitle(store.state) }

    @ViewBuilder private var content: some View {
        if store.state.showsTools {
            // First run's list (D-040): what is missing, Install with Homebrew; when everything is back the page reads again.
            let tools = store.scope(state: \.tools, action: \.tools)
            ToolChecklistView(.page(tools.state), idPrefix: "commands", actions: .page(tools))
                .task { tools.send(.onAppear) }
        } else {
            phaseContent
        }
    }

    @ViewBuilder private var phaseContent: some View {
        switch store.phase {
        case .noMachine:
            // One calm state (M03): nothing before the shell's first read, else the engine-off words with Create Default Machine.
            switch store.engine {
            case .unknown:
                Color.clear.accessibilityIdentifier("commands-no-machine")
            case let .creating(machine, progress):
                EngineOffView(kind: .creating(machine: machine, step: progress.current?.step.runningTitle, elapsed: ElapsedText.format(progress.elapsed)), noun: "commands", idPrefix: "commands")
            default:
                EngineOffView(kind: .noMachine, noun: "commands", idPrefix: "commands",
                              onCreateDefault: { store.send(.createDefaultTapped) }, onCustomize: { store.send(.customizeTapped) })
                    .accessibilityIdentifier("commands-no-machine")
            }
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
            EmptyView()     // the tool list above
        case .loaded:
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.xl) {
                    if let banner = store.stoppedBanner {
                        NoticeBox(tint: banner == .failed(store.machine?.name ?? "") ? .red : .orange) {
                            HStack(spacing: CastleSpace.m) {
                                Text(banner.sentence).font(.castle(.body)).fixedSize(horizontal: false, vertical: true)
                                    .accessibilityIdentifier("commands-stopped-line")
                                Spacer(minLength: CastleSpace.s)
                                if let title = banner.button {
                                    Button(title) { store.send(.startTapped) }
                                        .buttonStyle(.castle(.primary, size: .small))
                                        .accessibilityIdentifier("commands-start")
                                }
                            }
                        }
                        .accessibilityElement(children: .contain)
                        .accessibilityIdentifier("commands-stopped-note")
                    }
                    if let getStarted = store.getStarted {
                        GetStartedView(store: store, getStarted: getStarted)
                    }
                    if let problem = store.problem {
                        Text(problem).font(.castle(.body)).foregroundStyle(p.redInk).accessibilityIdentifier("commands-problem")
                    }
                    ForEach(store.visibleGroups) { group in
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

/// "Get started": where docker commands in Terminal go; a Use button only when it is not the machine on show (M13).
private struct GetStartedView: View {
    let store: StoreOf<CommandsFeature>
    let getStarted: CommandsFeature.GetStarted
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: "sparkles").font(.system(size: CastleScale.callout)).foregroundStyle(p.text2)
                Text("Get started").font(.castle(.title, .semibold)).foregroundStyle(p.text)
            }
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
            HStack(spacing: CastleSpace.s) {
                Text(getStarted.sentence).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("commands-docker-target")
                switch getStarted {
                case .inUse:
                    Badge("In use", tone: .green).accessibilityIdentifier("commands-docker-in-use")
                case .waiting:
                    Badge("Waiting", tone: .orange).accessibilityIdentifier("commands-docker-waiting")
                case let .differs(_, machine):
                    Button("Use \(machine) for docker") { store.send(.useForDockerTapped) }
                        .buttonStyle(.castle(.secondary, size: .small))
                        .disabled(store.switching)
                        .accessibilityIdentifier("commands-docker-use")
                }
            }
            ForEach(CommandBuilder.getStarted) { item in
                CommandItemView(store: store, item: item)
            }
            if let line = store.state.socketLine {
                // Item 5 (T7): one plain line for apps that skip docker's contexts, with the value to copy.
                VStack(alignment: .leading, spacing: CastleSpace.xs) {
                    Text(line.sentence).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("commands-socket-line")
                    HStack(spacing: CastleSpace.s) {
                        Text(line.value).font(.system(size: CastleScale.caption + 1, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                            .lineLimit(1).truncationMode(.middle).accessibilityIdentifier("commands-socket-value")
                        Button("Copy") { store.send(.copyTapped(id: "docker-sock-host", command: line.value)) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                            .accessibilityIdentifier("commands-socket-copy")
                    }
                }
                .accessibilityElement(children: .contain).accessibilityIdentifier("commands-socket")
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("commands-get-started")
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
                CommandItemView(store: store, item: item)
            }
        }
    }
}

/// One copyable command: its name, a line of help, the command and Copy.
private struct CommandItemView: View {
    let store: StoreOf<CommandsFeature>
    let item: CommandItem
    @Environment(\.palette) private var p

    var body: some View {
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
