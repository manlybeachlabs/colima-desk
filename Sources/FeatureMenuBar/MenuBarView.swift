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
/// Order (docs/spec-menubar.md, T9): the header, Open Colima Desk, the Containers section, the Kubernetes line, the Machines section,
/// Help ▸, Settings…, Quit Colima Desk. `MenuBarPanel` draws the same items for snapshots.
public struct MenuBarContent: View {
    let store: StoreOf<MenuBarFeature>
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    public var body: some View {
        Text(store.header).disabled(true).accessibilityIdentifier("menubar-header")
        Button("Open Colima Desk") { store.send(.openTapped) }.keyboardShortcut("o").accessibilityIdentifier("menubar-open")
        Divider()
        switch store.phase {
        case .idle, .loading:
            Text("Looking for machines…").disabled(true)
        case .failed(let error):
            Text(store.notInstalled ? "Install it with Homebrew: brew install colima" : error.message).disabled(true)
            Button(store.notInstalled ? "Check Again" : "Try Again") { store.send(.refreshTapped) }.accessibilityIdentifier("menubar-retry")
        case .loaded:
            containersSection
            ForEach(store.state.kubernetesLines, id: \.machine) { line in
                Button(line.title) { store.send(.kubernetesTapped(line.machine)) }.accessibilityIdentifier("menubar-kubernetes-\(line.machine)")
            }
            Divider()
            machinesSection
        }
        Divider()
        if !store.helpItems.isEmpty {
            // OrbStack's status menu Help ▸ (parity B1): the app's Help menu items.
            Menu("Help") {
                ForEach(store.helpItems) { item in Button(item.title) { store.send(.helpTapped(item.id)) } }
            }
            .accessibilityIdentifier("menubar-help")
        }
        Button(UpdatesWords.checkForUpdates) { store.send(.checkForUpdatesTapped) }.accessibilityIdentifier("menubar-check-updates")
        Button("Settings…") { store.send(.settingsTapped) }.keyboardShortcut(",").accessibilityIdentifier("menubar-settings")
        Divider()
        Button("Quit Colima Desk") { store.send(.quitTapped) }.keyboardShortcut("q").accessibilityIdentifier("menubar-quit")
    }

    // MARK: Containers

    @ViewBuilder private var containersSection: some View {
        let section = store.state.containersSection
        Text("Containers").disabled(true).accessibilityIdentifier("menubar-containers-header")
        if store.state.updating { Text("Updating…").disabled(true).accessibilityIdentifier("menubar-containers-updating") }
        if section.groups.isEmpty || (section.isEmpty && !section.showsMachineHeaders && !store.state.updating) {
            Text("No containers running").disabled(true).accessibilityIdentifier("menubar-containers-empty")
        }
        ForEach(section.groups) { group in
            if section.showsMachineHeaders {
                Text(shortened(group.machine)).disabled(true).accessibilityIdentifier("menubar-containers-machine-\(group.machine)")
                if group.entries.isEmpty, !group.unknown { Text("No containers running").disabled(true) }
            }
            ForEach(group.entries) { entry in entryMenu(entry) }
            if let problem = store.readProblems[group.machine] { Text(problem).disabled(true) }
        }
        if section.hiddenCount > 0 {
            Button("\(section.hiddenCount) more in Colima Desk…") { store.send(.containersMoreTapped) }.accessibilityIdentifier("menubar-containers-more")
        }
        if let problem = store.containerProblem { Text(problem).disabled(true).accessibilityIdentifier("menubar-containers-problem") }
    }

    @ViewBuilder private func entryMenu(_ entry: MenuEntry) -> some View {
        switch entry {
        case let .project(name, machine, containers):
            let busy = store.containerBusy.contains("\(machine)/\(name)")
            Menu(shortened(name)) {
                ForEach(containers) { container in containerMenu(container) }
                Divider()
                Button("Restart All") { store.send(.projectActionTapped(machine: machine, project: name, .restart)) }.disabled(busy)
                Button("Stop All") { store.send(.projectActionTapped(machine: machine, project: name, .stop)) }.disabled(busy)
            }
            .accessibilityIdentifier("menubar-project-\(machine)-\(name)")
        case let .container(container):
            containerMenu(container)
        }
    }

    /// A container's submenu (OrbStack's container menu, short): Open in Browser per published TCP port, Logs, Terminal, Restart, Stop.
    private func containerMenu(_ container: MenuContainer) -> some View {
        let busy = store.containerBusy.contains(container.id)
        return Menu(shortened(container.name)) {
            if !container.ports.isEmpty {
                Text("Open in Browser").disabled(true)
                ForEach(container.ports, id: \.self) { port in
                    Button(MenuContainer.portTitle(port)) { store.send(.openPortTapped(container.url(port))) }
                }
                Divider()
            }
            Button("Logs") { store.send(.containerTabTapped(machine: container.machine, id: container.id, .logs)) }
            Button("Terminal") { store.send(.containerTabTapped(machine: container.machine, id: container.id, .terminal)) }
            Divider()
            Button("Restart") { store.send(.containerActionTapped(machine: container.machine, id: container.id, .restart)) }.disabled(busy)
            Button("Stop") { store.send(.containerActionTapped(machine: container.machine, id: container.id, .stop)) }.disabled(busy)
        }
        .accessibilityIdentifier("menubar-container-\(container.machine)-\(container.name)")
    }

    // MARK: Machines

    @ViewBuilder private var machinesSection: some View {
        let create = store.runningCreate
        Text("Machines").disabled(true).accessibilityIdentifier("menubar-machines-header")
        if let create, !store.machines.contains(where: { $0.name == create.machine }) {
            // The first machine (or one Colima does not list yet) is being created.
            Text(creatingTitle(create, now: Date())).disabled(true).accessibilityIdentifier("menubar-creating")
        } else if store.machines.isEmpty {
            Text("No machines yet").disabled(true)
            Button("Create Default Machine…") { store.send(.createDefaultTapped) }.accessibilityIdentifier("menubar-create-default")
        }
        ForEach(store.visibleMachines) { machine in
            Menu(store.state.machineTitle(machine)) {
                if let waiting = store.state.dockerWaiting(machine) { Text(waiting).disabled(true) }
                let items = store.state.machineItems(machine)
                ForEach(Array(items.enumerated()), id: \.element) { index, item in
                    if index > 0, item == .useForDocker || item == .open { Divider() }
                    machineButton(item, machine)
                }
            }
            .accessibilityIdentifier("menubar-machine-\(machine.name)")
            if let problem = store.problems[machine.name] { Text(problem).disabled(true) }
        }
        if store.hiddenCount > 0 {
            Button("\(store.hiddenCount) more in Colima Desk…") { store.send(.moreTapped) }.accessibilityIdentifier("menubar-more")
        }
    }

    @ViewBuilder private func machineButton(_ item: MachineItem, _ machine: Machine) -> some View {
        switch item {
        case .start, .stop:
            Button(item.title) { store.send(.itemTapped(machine.name)) }
        case .restart:
            Button(item.title) { store.send(.restartTapped(machine.name)) }
        case .useForDocker:
            let on = store.state.isDockerTarget(machine.name)
            Toggle(item.title, isOn: Binding(get: { on }, set: { if $0 { store.send(.useForDockerTapped(machine.name)) } }))
                .help("docker commands in Terminal go to \(machine.name).")
        case .open:
            Button(item.title) { store.send(.machineOpenTapped(machine.name)) }
        }
    }
}

/// "Stop default?" when a machine with running containers is stopped from the menu (the words of Monitor's question). Shown by the
/// app root over its window, like the quit question.
public struct MenuBarStopQuestion: View {
    let store: StoreOf<MenuBarFeature>
    public init(store: StoreOf<MenuBarFeature>) { self.store = store }

    public var body: some View {
        let name = store.stopQuestion ?? ""
        ConfirmDialog(
            "Stop \(name)?",
            message: MenuBarWords.stopMessage(running: store.state.runningContainers(of: name)),
            confirmTitle: "Stop",
            isDestructive: true,
            id: "menubar-stop-question",
            confirm: { store.send(.stopConfirmed) },
            cancel: { store.send(.stopCancelled) }
        )
    }
}

/// The menu's sentences.
public enum MenuBarWords {
    /// "Its 12 running containers stop too, and docker commands that use it stop working until you start it again."
    public static func stopMessage(running: Int?) -> String {
        let lead = running.map { $0 == 1 ? "Its running container stops too" : "Its \($0) running containers stop too" } ?? "Its containers stop too"
        return lead + ", and docker commands that use it stop working until you start it again."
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

    /// The line under "Don't ask again" (menubar-S36).
    public static let rememberNote = "You can change this in Settings > General."

    /// "Don't ask again" shows while the question asks: not while the machines stop nor after a stop failed (the answer is given by then).
    private var asking: Bool { store.quitError == nil && !store.quitStopping }

    public var body: some View {
        ConfirmDialog(
            "Quit Colima Desk?",
            message: message,
            confirmTitle: store.quitError == nil ? "Quit" : "Quit Anyway",
            checkbox: store.quitError == nil ? ConfirmCheckbox("Also stop the machines", isOn: store.stopOnQuit) { store.send(.quitStopToggled($0)) } : nil,
            secondCheckbox: asking ? ConfirmCheckbox("Don't ask again", isOn: store.rememberQuit, idSuffix: "remember") { store.send(.quitRememberToggled($0)) } : nil,
            note: asking ? Self.rememberNote : nil,
            id: "menubar-quit-question",
            confirm: { store.send(store.quitError == nil ? .quitConfirmed : .quitAnywayTapped) },
            cancel: { store.send(.quitCancelled) }
        )
    }
}

// MARK: - The picture of the menu (snapshots and the page of the same data)

/// A drawn copy of the menu for snapshots: the real menu is the system's, which cannot be rendered offscreen. The same items in the same
/// order as `MenuBarContent`; a submenu draws as a row with a chevron, and opens in place (indented) when pressed or listed in `expanded`.
public struct MenuBarPanel: View {
    @Environment(\.palette) private var p
    @Bindable var store: StoreOf<MenuBarFeature>
    @State private var expanded: Set<String>
    public init(store: StoreOf<MenuBarFeature>, expanded: Set<String> = []) {
        self.store = store
        _expanded = State(initialValue: expanded)
    }

    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            HStack(spacing: CastleSpace.s) {
                Image(nsImage: StatusIcon.image(for: store.iconState, frame: 2)).renderingMode(.template).foregroundStyle(p.text)
                    .accessibilityLabel(store.iconState.accessibilityText).accessibilityIdentifier("menubar-icon")
            }
            VStack(alignment: .leading, spacing: 0) {
                heading(store.header, id: "menubar-header")
                action("Open Colima Desk", shortcut: "⌘O", id: "menubar-open") { store.send(.openTapped) }
                separator
                switch store.phase {
                case .idle, .loading:
                    line("Looking for machines…")
                case .failed(let error):
                    line(store.notInstalled ? "Install it with Homebrew: brew install colima" : error.message, tone: store.notInstalled ? .gray : .red)
                    action(store.notInstalled ? "Check Again" : "Try Again", id: "menubar-retry") { store.send(.refreshTapped) }
                case .loaded:
                    containersSection
                    ForEach(store.state.kubernetesLines, id: \.machine) { line in
                        action(line.title, id: "menubar-kubernetes-\(line.machine)") { store.send(.kubernetesTapped(line.machine)) }
                    }
                    separator
                    machinesSection
                }
                separator
                if !store.helpItems.isEmpty { submenuRow("Help", id: "menubar-help") }
                action(UpdatesWords.checkForUpdates, id: "menubar-check-updates") { store.send(.checkForUpdatesTapped) }
                action("Settings…", shortcut: "⌘,", id: "menubar-settings") { store.send(.settingsTapped) }
                separator
                action("Quit Colima Desk", shortcut: "⌘Q", id: "menubar-quit") { store.send(.quitTapped) }
            }
            .padding(CastleSpace.s)
            .frame(width: 320)
            .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.card))
            .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(p.sep))
        }
        .padding(CastleSpace.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .confirmOverlay(isPresented: store.quitQuestion) { MenuBarQuitQuestion(store: store) }
        .confirmOverlay(isPresented: store.stopQuestion != nil) { MenuBarStopQuestion(store: store) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-menu-bar")
        .onAppear { store.send(.onAppear) }
    }

    private var separator: some View { Divider().padding(.vertical, CastleSpace.xs) }

    // MARK: Containers

    @ViewBuilder private var containersSection: some View {
        let section = store.state.containersSection
        heading("Containers", id: "menubar-containers-header")
        if store.state.updating { line("Updating…").accessibilityIdentifier("menubar-containers-updating") }
        if section.groups.isEmpty || (section.isEmpty && !section.showsMachineHeaders && !store.state.updating) {
            line("No containers running").accessibilityIdentifier("menubar-containers-empty")
        }
        ForEach(section.groups) { group in
            if section.showsMachineHeaders {
                heading(shortened(group.machine), id: "menubar-containers-machine-\(group.machine)")
                if group.entries.isEmpty, !group.unknown { line("No containers running") }
            }
            ForEach(group.entries) { entry in entryRows(entry) }
            if let problem = store.readProblems[group.machine] { line(problem, tone: .red) }
        }
        if section.hiddenCount > 0 {
            action("\(section.hiddenCount) more in Colima Desk…", id: "menubar-containers-more") { store.send(.containersMoreTapped) }
        }
        if let problem = store.containerProblem { line(problem, tone: .red).accessibilityIdentifier("menubar-containers-problem") }
    }

    @ViewBuilder private func entryRows(_ entry: MenuEntry) -> some View {
        switch entry {
        case let .project(name, machine, containers):
            let id = "menubar-project-\(machine)-\(name)"
            let busy = store.containerBusy.contains("\(machine)/\(name)")
            submenuRow(shortened(name), id: id, shape: .dot)
            if expanded.contains(id) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(containers) { container in containerRows(container) }
                    Divider().padding(.vertical, 2)
                    action("Restart All", id: "\(id)-restart-all", enabled: !busy) { store.send(.projectActionTapped(machine: machine, project: name, .restart)) }
                    action("Stop All", id: "\(id)-stop-all", enabled: !busy) { store.send(.projectActionTapped(machine: machine, project: name, .stop)) }
                }
                .padding(.leading, CastleSpace.l)
            }
        case let .container(container):
            containerRows(container)
        }
    }

    @ViewBuilder private func containerRows(_ container: MenuContainer) -> some View {
        let id = "menubar-container-\(container.machine)-\(container.name)"
        let busy = store.containerBusy.contains(container.id)
        submenuRow(shortened(container.name), id: id, shape: .dot)
        if expanded.contains(id) {
            VStack(alignment: .leading, spacing: 0) {
                if !container.ports.isEmpty {
                    line("Open in Browser")
                    ForEach(container.ports, id: \.self) { port in
                        action(MenuContainer.portTitle(port), id: "\(id)-port-\(port)") { store.send(.openPortTapped(container.url(port))) }
                    }
                    Divider().padding(.vertical, 2)
                }
                action("Logs", id: "\(id)-logs") { store.send(.containerTabTapped(machine: container.machine, id: container.id, .logs)) }
                action("Terminal", id: "\(id)-terminal") { store.send(.containerTabTapped(machine: container.machine, id: container.id, .terminal)) }
                Divider().padding(.vertical, 2)
                action("Restart", id: "\(id)-restart", enabled: !busy) { store.send(.containerActionTapped(machine: container.machine, id: container.id, .restart)) }
                action("Stop", id: "\(id)-stop", enabled: !busy) { store.send(.containerActionTapped(machine: container.machine, id: container.id, .stop)) }
            }
            .padding(.leading, CastleSpace.l)
        }
    }

    // MARK: Machines

    @ViewBuilder private var machinesSection: some View {
        heading("Machines", id: "menubar-machines-header")
        if let create = store.runningCreate, !store.machines.contains(where: { $0.name == create.machine }) {
            creatingLine(create).accessibilityIdentifier("menubar-creating")
        } else if store.machines.isEmpty {
            line("No machines yet")
            action("Create Default Machine…", id: "menubar-create-default") { store.send(.createDefaultTapped) }
        }
        ForEach(store.visibleMachines) { machine in
            machineRows(machine)
            if let problem = store.problems[machine.name] { line(problem, tone: .red) }
        }
        if store.hiddenCount > 0 { action("\(store.hiddenCount) more in Colima Desk…", id: "menubar-more") { store.send(.moreTapped) } }
    }

    @ViewBuilder private func machineRows(_ machine: Machine) -> some View {
        let id = "menubar-machine-\(machine.name)"
        let create = store.runningCreate.flatMap { $0.machine == machine.name ? $0 : nil }
        // The row opens its items in place; the name is the pressable element (its id), the `>_` mark stays its own element.
        HStack(spacing: CastleSpace.s) {
            Button { toggle(id) } label: {
                HStack(spacing: CastleSpace.s) {
                    StatusShapeView(create == nil ? shape(machine.status) : .arc)
                    Text(shortened(machine.name)).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel(store.state.machineTitle(machine))
            .accessibilityIdentifier(id)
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
            .font(.castle(.caption)).foregroundStyle(p.text2).fixedSize()
            chevron
        }
        .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
        .onTapGesture { toggle(id) }
        .accessibilityElement(children: .contain)
        if expanded.contains(id) {
            let items = store.state.machineItems(machine)
            VStack(alignment: .leading, spacing: 0) {
                if let waiting = store.state.dockerWaiting(machine) { line(waiting).accessibilityIdentifier("\(id)-waiting") }
                ForEach(Array(items.enumerated()), id: \.element) { index, item in
                    if index > 0, item == .useForDocker || item == .open { Divider().padding(.vertical, 2) }
                    machineItem(item, machine, id: id)
                }
            }
            .padding(.leading, CastleSpace.l)
        }
    }

    @ViewBuilder private func machineItem(_ item: MachineItem, _ machine: Machine, id: String) -> some View {
        switch item {
        case .start, .stop:
            action(item.title, id: "\(id)-\(item.rawValue)") { store.send(.itemTapped(machine.name)) }
        case .restart:
            action(item.title, id: "\(id)-restart") { store.send(.restartTapped(machine.name)) }
        case .useForDocker:
            let on = store.state.isDockerTarget(machine.name)
            Button { store.send(.useForDockerTapped(machine.name)) } label: {
                HStack(spacing: CastleSpace.s) {
                    Image(systemName: "checkmark").font(.castle(.caption, .semibold)).foregroundStyle(p.text).opacity(on ? 1 : 0)
                    Text(item.title).font(.castle(.body)).foregroundStyle(p.text)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(item.title)
            .accessibilityAddTraits(on ? .isSelected : [])
            .accessibilityIdentifier("\(id)-docker")
        case .open:
            action(item.title, id: "\(id)-open") { store.send(.machineOpenTapped(machine.name)) }
        }
    }

    // MARK: Pieces

    private func toggle(_ id: String) {
        if expanded.contains(id) { expanded.remove(id) } else { expanded.insert(id) }
    }

    private var chevron: some View {
        Image(systemName: "chevron.right").font(.castle(.caption, .semibold)).foregroundStyle(p.text3)
    }

    /// A submenu's row: its title (a status dot for a container or project), an optional count, the chevron; pressing it opens it in place.
    private func submenuRow(_ title: String, id: String, shape: StatusShape? = nil, detail: String? = nil) -> some View {
        Button { toggle(id) } label: {
            HStack(spacing: CastleSpace.s) {
                if let shape { StatusShapeView(shape) }
                Text(title).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: CastleSpace.s)
                if let detail { Text(detail).font(.castle(.caption)).foregroundStyle(p.text3).fixedSize() }
                chevron
            }
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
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

    /// A disabled header item of the menu ("Containers", "Machines", a machine's name, the top line).
    private func heading(_ text: String, id: String) -> some View {
        Text(text).font(.castle(.caption, .semibold)).foregroundStyle(p.text3).lineLimit(1).truncationMode(.middle)
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight - 4, alignment: .leading)
            .accessibilityIdentifier(id)
    }

    private func line(_ text: String, tone: Tone = .gray) -> some View {
        Text(text).font(.castle(.body)).foregroundStyle(tone == .red ? p.redInk : p.text2).fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, CastleSpace.s).frame(minHeight: CastleSpace.controlHeight, alignment: .leading)
    }

    private func action(_ title: String, shortcut: String? = nil, id: String, enabled: Bool = true, _ run: @escaping () -> Void) -> some View {
        Button(action: run) {
            HStack {
                Text(title).font(.castle(.body)).foregroundStyle(enabled ? p.text : p.text3).lineLimit(1).truncationMode(.middle)
                Spacer()
                if let shortcut { Text(shortcut).font(.castle(.caption)).foregroundStyle(p.text3) }
            }
            .padding(.horizontal, CastleSpace.s).frame(height: CastleSpace.controlHeight).contentShape(Rectangle())
        }
        .buttonStyle(.plain).disabled(!enabled).accessibilityIdentifier(id)
    }
}

/// The page root the app shows for the menu bar page (the picture of the menu).
public typealias MenuBarView = MenuBarPanel
