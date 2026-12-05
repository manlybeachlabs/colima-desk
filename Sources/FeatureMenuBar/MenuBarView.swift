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
        switch store.phase {
        case .idle, .loading:
            Text("Looking for machines…").disabled(true)
        case .failed(let error):
            Text(store.notInstalled ? "Colima is not installed" : error.message).disabled(true)
            if !store.notInstalled { Button("Try Again") { store.send(.refreshTapped) }.accessibilityIdentifier("menubar-retry") }
        case .loaded:
            if store.machines.isEmpty {
                Text("No machines yet").disabled(true)
            }
            ForEach(store.visibleMachines) { machine in
                let item = store.state.item(for: machine)
                Button {
                    store.send(.itemTapped(machine.name))
                } label: {
                    Text(rowTitle(machine, item: item))
                }
                .disabled(item == .none)
                .accessibilityIdentifier("menubar-machine-\(machine.name)")
                if let problem = store.problems[machine.name] { Text(problem).disabled(true) }
            }
            if store.hiddenCount > 0 {
                Button("\(store.hiddenCount) more in Colima Desk…") { store.send(.moreTapped) }.accessibilityIdentifier("menubar-more")
            }
        }
        Divider()
        Button("Open Colima Desk") { store.send(.openTapped) }.keyboardShortcut("o").accessibilityIdentifier("menubar-open")
        Button("Settings…") { store.send(.settingsTapped) }.keyboardShortcut(",").accessibilityIdentifier("menubar-settings")
        Divider()
        Button("Quit Colima Desk") { store.send(.quitTapped) }.keyboardShortcut("q").accessibilityIdentifier("menubar-quit")
    }

    private func rowTitle(_ machine: Machine, item: RowItem) -> String {
        let base = "\(shortened(machine.name))  ·  \(stateWord(machine.status))"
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
                Text(store.iconState.accessibilityText).font(.castle(.caption)).foregroundStyle(p.text2)
            }
            VStack(alignment: .leading, spacing: 0) {
                switch store.phase {
                case .idle, .loading:
                    line("Looking for machines…")
                case .failed(let error):
                    line(store.notInstalled ? "Colima is not installed" : error.message, tone: store.notInstalled ? .gray : .red)
                    if !store.notInstalled { action("Try Again", id: "menubar-retry") { store.send(.refreshTapped) } }
                case .loaded:
                    if store.machines.isEmpty { line("No machines yet") }
                    ForEach(store.visibleMachines) { machine in
                        row(machine)
                        if let problem = store.problems[machine.name] { line(problem, tone: .red) }
                    }
                    if store.hiddenCount > 0 { action("\(store.hiddenCount) more in Colima Desk…", id: "menubar-more") { store.send(.moreTapped) } }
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

    private func row(_ machine: Machine) -> some View {
        let item = store.state.item(for: machine)
        return HStack(spacing: CastleSpace.s) {
            StatusShapeView(shape(machine.status))
            Text(shortened(machine.name)).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: CastleSpace.s)
            Text(stateWord(machine.status)).font(.castle(.caption)).foregroundStyle(p.text2).frame(width: 64, alignment: .trailing)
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
