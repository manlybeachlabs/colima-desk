import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Long names are shortened in the middle.
func shortened(_ name: String, limit: Int = 28) -> String {
    guard name.count > limit else { return name }
    let head = (limit - 1) / 2 + 1, tail = limit - 1 - head
    return String(name.prefix(head)) + "…" + String(name.suffix(tail))
}

// MARK: - The real menu

/// The content of the menu bar extra (`MenuBarExtra { MenuBarContent(store:) } label: { MenuBarLabel(store:) }`, `.menu` style: the system's own menu).
public struct MenuBarContent: View {
    let store: StoreOf<MenuBarFeature>
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    public var body: some View {
        Text(store.header).disabled(true).accessibilityIdentifier("menubar-header")
        Divider()
        switch store.phase {
        case .idle, .loading:
            Text("Looking for machines…").disabled(true)
        case .failed(let error):
            Text(store.notInstalled ? "Install it with Homebrew: brew install colima" : error.message).disabled(true)
            Button(store.notInstalled ? "Check Again" : "Try Again") { store.send(.refreshTapped) }.accessibilityIdentifier("menubar-retry")
        case .loaded:
            let create = store.runningCreate
            if let create, !store.machines.contains(where: { $0.name == create.machine }) {
                // The first machine (or one Colima does not list yet) is being created.
                Text(creatingTitle(create, now: Date())).disabled(true).accessibilityIdentifier("menubar-creating")
            } else if store.machines.isEmpty {
                Text("No machines yet").disabled(true)
                Button("Create Default Machine…") { store.send(.createDefaultTapped) }.accessibilityIdentifier("menubar-create-default")
            }
            ForEach(store.visibleMachines) { machine in
                let item = store.state.item(for: machine)
                Button {
                    store.send(.itemTapped(machine.name))
                } label: {
                    Text(rowTitle(machine, item: item))
                }
                .disabled(item == .none || create?.machine == machine.name)
                .accessibilityIdentifier("menubar-machine-\(machine.name)")
                if let problem = store.problems[machine.name] { Text(problem).disabled(true) }
            }
            if store.hiddenCount > 0 {
                Button("\(store.hiddenCount) more in Colima Desk…") { store.send(.moreTapped) }.accessibilityIdentifier("menubar-more")
            }
            let contexts = store.state.contextItems
            if !contexts.isEmpty {
                Divider()
                Menu("Context") {
                    ForEach(contexts) { item in
                        Toggle(item.title, isOn: Binding(get: { item.checked }, set: { on in if on, let machine = item.machine { store.send(.contextPicked(machine)) } }))
                            .disabled(item.machine == nil)
                            .accessibilityIdentifier("menubar-context-\(item.id)")
                    }
                }
                .help("Where docker commands in Terminal go.")
                .accessibilityIdentifier("menubar-context")
            }
        }
        Divider()
        Button("Open Colima Desk") { store.send(.openTapped) }.keyboardShortcut("o").accessibilityIdentifier("menubar-open")
        if !store.helpItems.isEmpty {
            // OrbStack's status menu Help ▸ (parity B1): the app's Help menu items.
            Menu("Help") {
                ForEach(store.helpItems) { item in Button(item.title) { store.send(.helpTapped(item.id)) } }
            }
            .accessibilityIdentifier("menubar-help")
        }
        Button("Settings…") { store.send(.settingsTapped) }.keyboardShortcut(",").accessibilityIdentifier("menubar-settings")
        Divider()
        Button("Quit Colima Desk") { store.send(.quitTapped) }.keyboardShortcut("q").accessibilityIdentifier("menubar-quit")
    }

    private func rowTitle(_ machine: Machine, item: RowItem) -> String {
        if let create = store.runningCreate, create.machine == machine.name { return creatingTitle(create, now: Date()) }
        let mark = store.state.isDockerTarget(machine.name) ? ">_ " : ""
        let base = "\(mark)\(shortened(machine.name))  ·  \(stateWord(machine.status))"
        return item.title.map { "\(base)  —  \($0)" } ?? base
    }
}

/// The button in the menu bar: the status icon, animated while the state is changing.
public struct MenuBarLabel: View {
    let store: StoreOf<MenuBarFeature>
    @State private var frame = StatusIcon.firstFrame(for: .changing)
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    public var body: some View {
        let state = store.iconState
        Image(nsImage: StatusIcon.image(for: state, frame: state == .changing ? frame : 0))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(state.accessibilityText)
            .accessibilityIdentifier("menubar-icon")
            .task(id: state) {
                guard state == .changing else { return }
                while !Task.isCancelled {
                    try? await Task.sleep(for: .milliseconds(450))
                    frame = (frame + 1) % StatusIcon.frameCount
                }
            }
    }
}

/// The question Quit asks once when machines run: also stop them? Shown by the app root over its window.
public struct MenuBarQuitQuestion: View {
    @Bindable var store: StoreOf<MenuBarFeature>
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    /// The sentence under the title: the progress while the machines stop, the failure, or what the question is about.
    private var message: String {
        if store.quitStopping { return "Stopping \(store.machines.filter { $0.status == .running || $0.status == .starting }.map(\.name).joined(separator: ", "))…" }
        if let error = store.quitError { return error + ". Quit anyway, or cancel and try again." }
        let changing = store.changingNames
        if !changing.isEmpty {
            let names = changing.joined(separator: ", ")
            return "\(names) \(changing.count == 1 ? "is" : "are") still starting or stopping. Quitting now can leave \(changing.count == 1 ? "it" : "them") half done."
        }
        return "Your machines keep running in the background unless you stop them too."
    }

    public var body: some View {
        ConfirmDialog(
            "Quit Colima Desk?",
            message: message,
            confirmTitle: store.quitError == nil ? "Quit" : "Quit Anyway",
            checkbox: store.quitError == nil ? ConfirmCheckbox("Also stop the machines", isOn: store.stopOnQuit) { store.send(.quitStopToggled($0)) } : nil,
            id: "menubar-quit-question",
            confirm: { store.send(store.quitError == nil ? .quitConfirmed : .quitAnywayTapped) },
            cancel: { store.send(.quitCancelled) }
        )
    }
}

// MARK: - The picture of the menu (snapshots and the page of the same data)

/// A drawn copy of the menu for snapshots: the real menu is the system's, which cannot be rendered offscreen.
public struct MenuBarPanel: View {
    @Environment(\.palette) private var p
    @Bindable var store: StoreOf<MenuBarFeature>
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            HStack(spacing: CastleSpace.s) {
                Image(nsImage: StatusIcon.image(for: store.iconState, frame: 2)).renderingMode(.template).foregroundStyle(p.text)
                    .accessibilityLabel(store.iconState.accessibilityText).accessibilityIdentifier("menubar-icon")
                Text(store.header).font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier("menubar-header")
            }
            VStack(alignment: .leading, spacing: 0) {
                switch store.phase {
                case .idle, .loading:
                    line("Looking for machines…")
                case .failed(let error):
                    line(store.notInstalled ? "Install it with Homebrew: brew install colima" : error.message, tone: store.notInstalled ? .gray : .red)
                    action(store.notInstalled ? "Check Again" : "Try Again", id: "menubar-retry") { store.send(.refreshTapped) }
                case .loaded:
                    if let create = store.runningCreate, !store.machines.contains(where: { $0.name == create.machine }) {
                        creatingLine(create).accessibilityIdentifier("menubar-creating")
                    } else if store.machines.isEmpty {
                        line("No machines yet")
                        action("Create Default Machine…", id: "menubar-create-default") { store.send(.createDefaultTapped) }
                    }
                    ForEach(store.visibleMachines) { machine in
                        row(machine)
                        if let problem = store.problems[machine.name] { line(problem, tone: .red) }
                    }
                    if store.hiddenCount > 0 { action("\(store.hiddenCount) more in Colima Desk…", id: "menubar-more") { store.send(.moreTapped) } }
                    let contexts = store.state.contextItems
                    if !contexts.isEmpty {
                        Divider().padding(.vertical, CastleSpace.xs)
                        contextSection(contexts)
                    }
                }
                Divider().padding(.vertical, CastleSpace.xs)
                action("Open Colima Desk", shortcut: "⌘O", id: "menubar-open") { store.send(.openTapped) }
                action("Settings…", shortcut: "⌘,", id: "menubar-settings") { store.send(.settingsTapped) }
                Divider().padding(.vertical, CastleSpace.xs)
                action("Quit Colima Desk", shortcut: "⌘Q", id: "menubar-quit") { store.send(.quitTapped) }
            }
            .padding(CastleSpace.s)
            .frame(width: 300)
            .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.card))
            .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(p.sep))
        }
        .padding(CastleSpace.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .confirmOverlay(isPresented: store.quitQuestion) { MenuBarQuitQuestion(store: store) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-menu-bar")
        .onAppear { store.send(.onAppear) }
    }

    private func shape(_ status: MachineStatus) -> StatusShape {
        switch status {
        case .running: .dot
        case .stopped: .ring
        case .starting, .stopping: .arc
        case .error: .triangle
        }
    }

    /// "work · Creating… 1:12", the time ticking.
    private func creatingLine(_ create: DeskOperation) -> some View {
        TimelineView(.periodic(from: create.started, by: 1)) { context in
            HStack(spacing: CastleSpace.s) {
                StatusShapeView(.arc)
                Text(creatingTitle(create, now: context.date)).font(.castle(.body)).monospacedDigit().foregroundStyle(p.text).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight)
        }
    }

    /// The drawn Context submenu: a heading and its items, docker's current one checked.
    private func contextSection(_ items: [ContextItem]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("Context").font(.castle(.body)).foregroundStyle(p.text)
                Spacer()
                Image(systemName: "chevron.right").font(.castle(.caption, .semibold)).foregroundStyle(p.text3)
            }
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight)
            ForEach(items) { item in
                Button { if let machine = item.machine { store.send(.contextPicked(machine)) } } label: {
                    HStack(spacing: CastleSpace.s) {
                        Image(systemName: "checkmark").font(.castle(.caption, .semibold)).foregroundStyle(p.text).opacity(item.checked ? 1 : 0)
                        Text(item.title).font(.castle(.body)).foregroundStyle(item.machine == nil ? p.text2 : p.text).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 0)
                    }
                    .padding(.leading, CastleSpace.l).padding(.trailing, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(item.machine == nil)
                .accessibilityLabel(item.title)
                .accessibilityAddTraits(item.checked ? .isSelected : [])
                .accessibilityIdentifier("menubar-context-\(item.id)")
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("menubar-context")
    }

    private func row(_ machine: Machine) -> some View {
        let create = store.runningCreate.flatMap { $0.machine == machine.name ? $0 : nil }
        let item = create == nil ? store.state.item(for: machine) : .none
        return HStack(spacing: CastleSpace.s) {
            StatusShapeView(create == nil ? shape(machine.status) : .arc)
            Text(shortened(machine.name)).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
            if store.state.isDockerTarget(machine.name) {
                Text(">_").font(.system(size: CastleScale.caption, weight: .semibold, design: .monospaced)).foregroundStyle(p.text2)
                    .help("docker commands in Terminal use \(machine.name).")
                    .accessibilityLabel("docker commands use it")
                    .accessibilityIdentifier("menubar-docker-\(machine.name)")
            }
            Spacer(minLength: CastleSpace.s)
            Group {
                if let create {
                    TimelineView(.periodic(from: create.started, by: 1)) { context in
                        Text("Creating… \(ElapsedText.format(context.date.timeIntervalSince(create.started)))").monospacedDigit()
                    }
                } else {
                    Text(stateWord(machine.status))
                }
            }
            .font(.castle(.caption)).foregroundStyle(p.text2).fixedSize().frame(minWidth: 64, alignment: .trailing)
            Group {
                if let title = item.title {
                    Button(title) { store.send(.itemTapped(machine.name)) }.buttonStyle(.castle(.plain)).fixedSize().accessibilityIdentifier("menubar-machine-\(machine.name)")
                } else {
                    Color.clear
                }
            }
            .frame(width: 56, alignment: .trailing)
        }
        .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight)
        .accessibilityElement(children: .contain)
    }

    private func line(_ text: String, tone: Tone = .gray) -> some View {
        Text(text).font(.castle(.body)).foregroundStyle(tone == .red ? p.redInk : p.text2).fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, CastleSpace.s).frame(minHeight: CastleSpace.controlHeight, alignment: .leading)
    }

    private func action(_ title: String, shortcut: String? = nil, id: String, _ run: @escaping () -> Void) -> some View {
        Button(action: run) {
            HStack {
                Text(title).font(.castle(.body)).foregroundStyle(p.text)
                Spacer()
                if let shortcut { Text(shortcut).font(.castle(.caption)).foregroundStyle(p.text3) }
            }
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }
}

/// The page root the app shows for the menu bar page (the picture of the menu).
public typealias MenuBarView = MenuBarPanel
