import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The sizes of the window (layout facts, not design tokens).
public enum ShellWindow {
    /// The smallest window is 1040 x 680 **as a whole window** (title bar included). SwiftUI's minimum is of the content under the title bar
    /// (52 pt on macOS 26, the toolbar's band), so the content minimum is the window's minus that band (Castle's FleetRootView rule).
    public static let minContentWidth: CGFloat = 1040
    public static let minContentHeight: CGFloat = 628
    /// The title band of the window (where the toolbar sits); an offscreen render draws it itself.
    public static let titleBand: CGFloat = 52
    /// The sidebar's width: 168, fixed (the reference app's sidebar does not resize).
    public static let sidebarWidth: CGFloat = 168
    /// The split view's column width for it: the live sidebar floats 12 pt in from both edges (macOS 26), so the column is 24 wider than what
    /// is seen (a live capture of a 168 column shows 144).
    public static let sidebarColumn: CGFloat = sidebarWidth + 24
    /// The width of the machine picker's list.
    public static let pickerWidth: CGFloat = 380
    public static let pickerMaxListHeight: CGFloat = 360
    /// The longest machine name the picker's label shows before it cuts the end.
    public static let pickerLabelMaxWidth: CGFloat = 220
}

/// The main window: the sidebar (groups, badges, the glass hide toggle), the machine picker in the title row, the page of the chosen row and the toast.
/// The app root passes the page views: `ShellView(store: shellStore) { item in page(item) }`. The page draws its own title row (`PageFrame`: title, subtitle, trailing toolbar).
/// Layout copied from Castle's `FleetRootView` and `SidebarView`.
public struct ShellView<Detail: View>: View {
    @Bindable var store: StoreOf<ShellFeature>
    let detail: (SidebarItem) -> Detail
    @Environment(\.isStaticRender) private var isStatic

    public init(store: StoreOf<ShellFeature>, @ViewBuilder detail: @escaping (SidebarItem) -> Detail) {
        self.store = store
        self.detail = detail
    }

    public var body: some View {
        PaletteRoot {
            Group {
                if isStatic { StaticShell(store: store, detail: detail) } else { split }
            }
            .toast(store.toast)
        }
        .frame(minWidth: ShellWindow.minContentWidth, minHeight: ShellWindow.minContentHeight)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-shell")
        .task { await store.send(.onAppear).finish() }
    }

    private var split: some View { LiveShell(store: store, detail: detail) }
}

/// The live window: a fixed 168 sidebar (the split view of the system ignored its column widths: a live capture showed 144) and the page,
/// under one toolbar row of 52. The shell puts the sidebar toggle at the traffic lights; a page that draws its own toolbar row (`ownsToolbar`:
/// title, buttons, tabs, actions, `pageToolbar`) gets the machine picker for its subtitle and Open in New Window through `shellToolbar`;
/// any other page gets them from the shell's row.
private struct LiveShell<Detail: View>: View {
    let store: StoreOf<ShellFeature>
    let detail: (SidebarItem) -> Detail
    @Environment(\.palette) private var p

    var body: some View {
        HStack(spacing: 0) {
            if store.sidebarVisible {
                ShellSidebar(store: store)
                    .frame(width: ShellWindow.sidebarWidth)
                    .frame(maxHeight: .infinity)
                    .background(p.sidebar.ignoresSafeArea(.container, edges: .top))
                Rectangle().fill(p.sep).frame(width: 1).ignoresSafeArea(.container, edges: .top)
            }
            detail(store.selection)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .environment(\.shellToolbar, ShellToolbarParts.of(store))
                .environment(\.engineOffExtras, EngineOffExtras.of(store))
                .overlay(alignment: .bottomTrailing) { DockerTargetMarker(store: store) }
        }
        .toolbar {
            // The toggle draws its own glass circle (the round buttons' 38 pt): the toolbar's shared background drew a 44 x 52 capsule
            // that read as an oval floating away from the window buttons (owner's last notes T1).
            // A container, so the button keeps its own frame (the circle) instead of the item's 44 x 52.
            ToolbarItem(placement: .navigation) { HStack(spacing: 0) { SidebarToggleButton(store: store) }.accessibilityElement(children: .contain) }
                .sharedBackgroundVisibility(.hidden)
            // About and Settings (the pages that do not draw their own row) show only the toggle: no machine picker, docker chip or
            // Open in New Window, which mean nothing there (EV2-12).
        }
        .toolbar(removing: .title)
    }
}

extension ShellToolbarParts {
    /// The shell's parts of a page's toolbar row: the compact picker and the docker chip (pages that follow a machine), Open in New Window,
    /// where the page starts.
    @MainActor static func of(_ store: StoreOf<ShellFeature>) -> ShellToolbarParts {
        ShellToolbarParts(
            machine: store.selection.showsPickerInToolbar
                ? AnyView(HStack(spacing: CastleSpace.xs) { MachinePicker(store: store, compact: true).fixedSize(); DockerTargetLine(store: store, compact: true) })
                : nil,
            openInNewWindow: AnyView(OpenInNewWindowButton(store: store, glass: true)),
            pageX: store.sidebarVisible ? ShellWindow.sidebarWidth + 1 : 0)
    }
}

extension EngineOffExtras {
    /// The shell's blocks for every page's engine-off state: the Machines empty page's caption, engine block and why Create is off (EV2-05,
    /// EV2-08), and the not-installed tool list with Install with Homebrew (EV2-06).
    @MainActor static func of(_ store: StoreOf<ShellFeature>) -> EngineOffExtras {
        @Dependency(\.hostClient) var host
        let engine = store.scope(state: \.engine, action: \.engine)
        let tools = store.scope(state: \.tools, action: \.tools)
        return EngineOffExtras(
            engineBlock: { prefix in
                AnyView(EngineChoiceView(.engine(engine.state), idPrefix: prefix, actions: .engine(engine))
                    .frame(minWidth: 1, minHeight: 1)
                    .task { if engine.capability == nil { engine.send(.load(refresh: false)) } })
            },
            caption: engine.capability == nil ? nil : engine.state.caption(hostMemoryBytes: host.memoryBytes()),
            createBlockedReason: engine.state.blockedReason,
            toolList: { prefix in
                AnyView(ToolChecklistView(.page(tools.state), idPrefix: prefix, actions: .page(tools)).task { tools.send(.onAppear) })
            })
    }
}

/// Open in New Window (⌘I): the selected item in its own window; off with nothing selected (parity C11).
struct OpenInNewWindowButton: View {
    let store: StoreOf<ShellFeature>
    let glass: Bool
    var body: some View {
        let button = Button { store.send(.openInNewWindowTapped) } label: { Image(systemName: "macwindow.badge.plus") }
            .disabled(!store.canOpenInNewWindow)
            .help("Open in New Window (⌘I)").accessibilityLabel("Open in New Window").accessibilityIdentifier("shell-open-new-window")
        if glass { button.buttonStyle(ToolbarIconButtonStyle()) } else { button }
    }
}

extension SidebarItem {
    /// The page draws the window's toolbar row itself (`pageToolbar`: OrbStack's one row with the title, the list's buttons, the item's tabs
    /// and actions); the shell lends it the machine picker and Open in New Window.
    public var ownsToolbar: Bool {
        switch self {
        case .containers, .images, .volumes, .networks, .machines, .pods, .services, .monitor, .commands, .about: true
        case .settings: false
        }
    }

    /// The machine picker (and the docker chip) starts the page's toolbar subtitle: the Docker and Kubernetes pages, and Activity Monitor and
    /// Commands, which had it in the shell's row before they drew their own (one toolbar row on every page).
    public var showsPickerInToolbar: Bool { followsMachine || self == .monitor || self == .commands }
}

/// The window drawn without AppKit (an offscreen render has no split view and no toolbar): the same sidebar under a band with the toggle, and
/// the page; a page that does not draw its own toolbar row gets the shell's band (picker, docker chip) across the page.
private struct StaticShell<Detail: View>: View {
    let store: StoreOf<ShellFeature>
    let detail: (SidebarItem) -> Detail
    @Environment(\.palette) private var p

    /// Room for the traffic lights the offscreen render does not draw: the toggle sits at x = 92 as in the live toolbar.
    private let trafficLights: CGFloat = 80

    var body: some View {
        let owns = store.selection.ownsToolbar
        ZStack(alignment: .topLeading) {
            HStack(spacing: 0) {
                if store.sidebarVisible {
                    p.sidebar.frame(width: ShellWindow.sidebarWidth)
                    Rectangle().fill(p.sep).frame(width: 1)
                }
                p.page
            }
            HStack(alignment: .top, spacing: 0) {
                if store.sidebarVisible {
                    VStack(spacing: 0) {
                        Color.clear.frame(height: ShellWindow.titleBand)
                        ShellSidebar(store: store).frame(maxHeight: .infinity)
                    }
                    .frame(width: ShellWindow.sidebarWidth)
                    Rectangle().fill(p.sep).frame(width: 1)
                }
                VStack(spacing: 0) {
                    if !owns { Color.clear.frame(height: ShellWindow.titleBand) }
                    detail(store.selection)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                        .environment(\.shellToolbar, ShellToolbarParts.of(store))
                .environment(\.engineOffExtras, EngineOffExtras.of(store))
                        .overlay(alignment: .bottomTrailing) { DockerTargetMarker(store: store) }
                }
            }
            HStack(spacing: CastleSpace.s) {
                SidebarToggleButton(store: store)   // About and Settings: no picker or docker chip (EV2-12)
            }
            .padding(.leading, trafficLights + CastleSpace.m)
            .frame(height: ShellWindow.titleBand)
            if store.pickerPresented {
                MachinePickerList(store: store)
                    .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.card))
                    .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(p.sep))
                    .shadow(color: p.scrim, radius: CastleSpace.m, y: CastleSpace.xs)
                    .padding(.top, ShellWindow.titleBand - CastleSpace.xs)
                    .padding(.leading, owns ? ShellWindow.sidebarWidth + 1 + PageToolbarMetrics.titleInset : trafficLights + CastleSpace.m + 36)
            }
            if store.dockerPopoverPresented {
                DockerTargetPopover(store: store)
                    .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.card))
                    .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(p.sep))
                    .shadow(color: p.scrim, radius: CastleSpace.m, y: CastleSpace.xs)
                    .padding(.top, ShellWindow.titleBand - CastleSpace.xs)
                    .padding(.leading, owns ? ShellWindow.sidebarWidth + 1 + 60 : trafficLights + CastleSpace.m + 150)
            }
        }
        .background(p.page)
    }
}

// MARK: - Sidebar

/// The sidebar: a header per group, rows with line icons in the accent and red badges, Settings at the foot, the round glass hide toggle at the top right.
/// Copied from Castle's `ShellSidebar` (SidebarView.swift), drawn with CastleDesign's `SidebarRow` and `SectionHeader`.
struct ShellSidebar: View {
    let store: StoreOf<ShellFeature>

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            CastleScroll {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(SidebarGroup.allCases, id: \.self) { group in
                        SectionHeader(group.title)
                        ForEach(group.items, id: \.self) { row($0) }
                    }
                }
                .padding(.horizontal, CastleSpace.s)
            }
            VStack(alignment: .leading, spacing: 2) { row(.about); row(.settings) }   // About just above Settings, same rows (D-041)
                .padding(CastleSpace.s)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sidebar")
    }

    private func row(_ item: SidebarItem) -> some View {
        SidebarRow(item.title, symbol: item.symbol, badge: store.state.badge(item), selected: store.selection == item) {
            store.send(.sidebarSelected(item))
        }
        .help(item.helpText)
        .accessibilityIdentifier("sidebar-\(item.rawValue)")
    }
}

/// The sidebar toggle in the toolbar next to the traffic lights: hides the sidebar, or brings the folded one back. A true 38 pt glass circle
/// (the refresh, filter and New buttons' look), 16 pt after the zoom button on the window buttons' centre line; it stays put when the sidebar
/// hides (owner's last notes T1). The item keeps its 44 pt width, so the page title's place after it does not move.
private struct SidebarToggleButton: View {
    let store: StoreOf<ShellFeature>
    var body: some View {
        let visible = store.sidebarVisible
        Button { store.send(visible ? .hideSidebarTapped : .showSidebarTapped) } label: { Image(systemName: "sidebar.leading") }
            .buttonStyle(ToolbarIconButtonStyle(slot: false))
            .help(visible ? "Hide Sidebar" : "Show Sidebar")
            .accessibilityLabel(visible ? "Hide Sidebar" : "Show Sidebar")
            .accessibilityIdentifier(visible ? "shell-hide-sidebar" : "shell-show-sidebar")
            .padding(.leading, PageToolbarMetrics.toggleLead)
            .padding(.trailing, PageToolbarMetrics.buttonSlot - PageToolbarMetrics.button - PageToolbarMetrics.toggleLead)
    }
}

// MARK: - Machine picker

/// The machine picker in the title row: the chosen machine with its state dot; pressing it opens the list of machines.
struct MachinePicker: View {
    @Bindable var store: StoreOf<ShellFeature>
    /// In a page's subtitle ("default ▾ · 12 images"): the name and a chevron in the subtitle's words, no capsule.
    var compact = false
    @Environment(\.isStaticRender) private var isStatic
    @Environment(\.palette) private var p

    var body: some View {
        let button = Group {
            if compact {
                Button { store.send(.pickerTapped) } label: { compactLabel }.buttonStyle(.plain)
            } else {
                Button { store.send(.pickerTapped) } label: { label }.buttonStyle(.castle(.secondary, size: .small))
            }
        }
            .help("The machine the Docker and Kubernetes pages show")
            .accessibilityLabel("Machine")
            .accessibilityValue(store.runningCreate.map { "\(store.pickerTitle), \($0.machine) creating" } ?? store.pickerTitle)
            .accessibilityIdentifier("shell-machine-picker")
        if isStatic {
            button
        } else {
            button.popover(isPresented: $store.pickerPresented.sending(\.pickerPresentationChanged), arrowEdge: .bottom) {
                PaletteRoot { MachinePickerList(store: store) }
            }
        }
    }

    private var tone: Tone {
        switch store.load {
        case .loading: .gray
        case let .failed(error): error.code == .colimaNotInstalled ? .gray : .red
        case .loaded: Self.tone(store.currentMachine, engine: store.engineState, operations: store.operations)
        }
    }

    /// The picked machine's dot: the engine state when it is about that machine (so the dot and the pages tell one story), a stop in
    /// flight turns it orange at once (r4: it stayed green for seconds after Stop), else the machine's own state.
    static func tone(_ machine: Machine?, engine: EngineState, operations: [DeskOperation]) -> Tone {
        guard let machine else { return .gray }
        if operations.contains(where: { !$0.state.isFinished && $0.machine == machine.name && ($0.kind == .stop || $0.kind == .delete) }) { return .orange }
        guard engine.machine == machine.name else { return machine.status.tone }
        switch engine {
        case .running: return .green
        case .starting, .creating: return .orange
        case .startFailed: return .red
        case .stopped: return machine.status == .error ? .red : .gray
        case .unknown, .noColima, .noMachine: return machine.status.tone
        case .unavailable: return .red
        }
    }

    private var label: some View {
        // A create runs (M20): "work · Creating… 1:12", the time ticking; when another machine is on show, its name stays first.
        let create = store.runningCreate
        let own = create.map { $0.machine == store.currentMachine?.name || store.currentMachine == nil } ?? false
        return HStack(spacing: CastleSpace.s) {
            StatusDot(own ? .orange : tone)
            if !own {
                Text(store.pickerTitle).lineLimit(1).truncationMode(.tail).frame(maxWidth: ShellWindow.pickerLabelMaxWidth, alignment: .leading).fixedSize()
            }
            if let create {
                TimelineView(.periodic(from: create.started, by: 1)) { context in
                    Text(own ? MachinePicker.creatingTitle(create, now: context.date) : "· " + MachinePicker.creatingTitle(create, now: context.date))
                        .monospacedDigit().lineLimit(1).fixedSize()
                        .foregroundStyle(own ? p.text : p.text2)
                }
            }
            Image(systemName: "chevron.down").font(.castle(.caption, .semibold))
        }
    }

    /// "default ▾" in the subtitle's size and colour; "work · Creating… 1:12" while a create runs.
    private var compactLabel: some View {
        let create = store.runningCreate
        let own = create.map { $0.machine == store.currentMachine?.name || store.currentMachine == nil } ?? false
        return HStack(spacing: 2) {
            if let create, own {
                TimelineView(.periodic(from: create.started, by: 1)) { context in
                    Text(MachinePicker.creatingTitle(create, now: context.date)).monospacedDigit().lineLimit(1).fixedSize()
                }
            } else {
                Text(store.pickerTitle).lineLimit(1).truncationMode(.tail).frame(maxWidth: ShellWindow.pickerLabelMaxWidth / 2, alignment: .leading).fixedSize()
            }
            Image(systemName: "chevron.down").font(.system(size: 8, weight: .bold)).foregroundStyle(p.text3)
        }
        .font(.castle(.caption, .medium))
        .foregroundStyle(p.text2)
        .contentShape(Rectangle())
    }

    /// "work · Creating… 1:12".
    static func creatingTitle(_ create: DeskOperation, now: Date) -> String {
        "\(create.machine) · Creating… \(ElapsedText.format(now.timeIntervalSince(create.started)))"
    }
}

/// The shell's sentences that other surfaces share (synthesis §5).
public enum ShellWords {
    /// Each Colima machine is its own Docker engine (Docker Desktop and OrbStack have one).
    public static let ownThings = "Each machine has its own containers, images, volumes and networks."
}

/// The open picker: every machine with its state dot and state word, then Manage Machines; or what to do when there is none.
struct MachinePickerList: View {
    let store: StoreOf<ShellFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text("Show containers of").font(.castle(.caption, .semibold)).foregroundStyle(p.text2)
                .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.xs)
                .accessibilityAddTraits(.isHeader)
            if !store.machines.isEmpty {
                // What surprises a Docker Desktop or OrbStack user on a second machine: it starts empty (words, T7).
                Text(ShellWords.ownThings).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, CastleSpace.s).padding(.bottom, 2)
                    .accessibilityIdentifier("shell-picker-own")
            }
            content
            if let target = store.dockerTarget, target.contextName != nil, !target.isColima {
                // docker commands go to another Docker app: say so, with a Use for the machine on show (M10, §5 picker popover).
                OtherDockerRow(store: store, words: target.words)
            }
            Rectangle().fill(p.sep).frame(height: 1).padding(.vertical, CastleSpace.xs)
            if !store.machines.isEmpty {
                PickerRow(title: "New Machine…", symbol: "plus") { store.send(.newMachineTapped) }
                    .accessibilityIdentifier("shell-picker-new-machine")
            }
            PickerRow(title: "Manage Machines…", symbol: "server.rack") { store.send(.manageMachinesTapped) }
                .accessibilityIdentifier("shell-manage-machines")
        }
        .padding(CastleSpace.s)
        .frame(width: ShellWindow.pickerWidth)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("shell-machine-list")
    }

    @ViewBuilder private var content: some View {
        switch store.load {
        case let .failed(error):
            NoticeBox(tint: error.code == .colimaNotInstalled ? .gray : .red) {
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    Text(error.message).font(.castle(.body, .medium)).fixedSize(horizontal: false, vertical: true)
                    if let recovery = error.recovery { Text(recovery).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true) }
                    Button("Try Again") { store.send(.retryTapped) }
                        .buttonStyle(.castle(.secondary, size: .small))
                        .accessibilityIdentifier("shell-retry")
                }
            }
        case .loading where store.machines.isEmpty:
            Text("Loading machines…").font(.castle(.body)).foregroundStyle(p.text2).padding(CastleSpace.s)
        default:
            if store.machines.isEmpty {
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    Text("No machine yet. A machine runs Docker and Kubernetes for the other pages.")
                        .font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    Button("New Machine…") { store.send(.newMachineTapped) }
                        .buttonStyle(.castle(.primary, size: .small))
                        .accessibilityIdentifier("shell-new-machine")
                }
                .padding(CastleSpace.s)
            } else {
                CastleScroll {
                    VStack(alignment: .leading, spacing: 2) {
                        // One fixed slot for "Use for docker" on every row when any row offers it, so the state words line up.
                        let offersUse = store.dockerTarget != nil && store.machines.contains { canUse($0) }
                        ForEach(store.machines) { machine in
                            let docker = store.dockerTarget?.uses(machine.name) ?? false
                            HStack(spacing: CastleSpace.xs) {
                                MachineRow(machine: machine, chosen: machine.name == store.selectedMachine, docker: docker) { store.send(.machinePicked(machine.name)) }
                                    .accessibilityIdentifier("shell-machine-\(machine.name)")
                                if offersUse {
                                    Group {
                                        if canUse(machine) {
                                            Button("Use for docker") { store.send(.useForDockerTapped(machine.name)) }
                                                .buttonStyle(.castle(.plain, size: .small))
                                                .lineLimit(1).fixedSize()
                                                .help("Make docker commands in Terminal use \(machine.name).")
                                                .accessibilityIdentifier("shell-machine-\(machine.name)-use")
                                        } else {
                                            Color.clear.frame(height: 1).accessibilityHidden(true)
                                        }
                                    }
                                    .frame(width: 112, alignment: .trailing)
                                }
                            }
                        }
                    }
                }
                .frame(maxHeight: ShellWindow.pickerMaxListHeight)
                .fixedSize(horizontal: false, vertical: store.machines.count <= 8)
            }
        }
    }
}

extension MachinePickerList {
    /// A running machine docker commands do not use offers "Use for docker".
    func canUse(_ machine: Machine) -> Bool {
        machine.status == .running && store.dockerTarget != nil && !(store.dockerTarget?.uses(machine.name) ?? false)
    }
}

/// One machine in the picker: state dot, name (cut at the end), the `>_ docker` tag on docker's machine, state word, a check on the chosen one.
private struct MachineRow: View {
    let machine: Machine
    let chosen: Bool
    var docker = false
    let action: () -> Void
    @Environment(\.palette) private var p
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.s) {
                StatusDot(machine.status.tone)
                Text(machine.name).font(.castle(.body, chosen ? .semibold : .regular)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
                    .layoutPriority(1)
                    .fixedSize(horizontal: machine.name.count <= 16, vertical: false)     // a short name is never cut
                if docker { DockerTag(withWord: true).help("docker commands in Terminal use \(machine.name).") }
                Spacer(minLength: CastleSpace.s)
                Text(machine.status.word).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize()
                Image(systemName: "checkmark").font(.castle(.caption, .semibold)).foregroundStyle(p.accent).opacity(chosen ? 1 : 0)
            }
            .padding(.horizontal, CastleSpace.s).frame(minHeight: CastleSpace.controlHeight)
            .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(hover ? p.rowHover : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityLabel(machine.name)
        .accessibilityValue(docker ? "\(machine.status.word), docker commands use it" : machine.status.word)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

/// A plain action row of the picker (Manage Machines).
private struct PickerRow: View {
    let title: String
    let symbol: String
    let action: () -> Void
    @Environment(\.palette) private var p
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            IconLabel(title, symbol: symbol)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, CastleSpace.s).frame(minHeight: CastleSpace.controlHeight)
                .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(hover ? p.rowHover : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
    }
}

// MARK: - Where docker commands go

/// The `>_` tag: docker commands in Terminal go to this machine (with the word "docker" in the picker's list).
struct DockerTag: View {
    var withWord = false
    @Environment(\.palette) private var p

    var body: some View {
        Text(withWord ? ">_ docker" : ">_")
            .font(.system(size: CastleScale.caption, weight: .semibold, design: .monospaced))
            .foregroundStyle(p.text2)
            .padding(.horizontal, CastleSpace.xs + 2)
            .frame(minHeight: 18)
            .background(Capsule().fill(p.fill))
            .fixedSize()
    }
}

/// After the picker: the `>_` tag when docker commands go to the machine on show; when they go elsewhere, one quiet chip with an amber dot,
/// `>_` and where docker points (">_ Docker Desktop", ">_ default"), which opens a popover with the full sentence and
/// "Use <machine> for docker commands" (T2, M10: the two never look the same); nothing while it is unknown.
struct DockerTargetLine: View {
    @Bindable var store: StoreOf<ShellFeature>
    var compact = false
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        if let waiting = store.dockerWaitingFor, waiting == store.currentMachine?.name {
            // T7: the chosen machine is stopped; its context is kept, so docker commands wait for it (never another app).
            let chip = Button { store.send(.dockerChipTapped) } label: {
                HStack(spacing: CastleSpace.xs) {
                    Circle().fill(p.orange).frame(width: 6, height: 6).accessibilityHidden(true)
                    Text(">_").font(.system(size: CastleScale.caption, weight: .semibold, design: .monospaced)).fixedSize()
                    Text(Self.waitingWord).font(.castle(.caption, .medium)).lineLimit(1).truncationMode(.tail)
                }
                .foregroundStyle(p.text2)
                .padding(.horizontal, CastleSpace.s - 2)
                .frame(minHeight: 18)
                .background(Capsule().fill(p.fill))
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
            .fixedSize(horizontal: false, vertical: true)
            .layoutPriority(-1)
            .help(DockerTarget.waitingSentence(machine: waiting))
            .accessibilityLabel(DockerTarget.waitingSentence(machine: waiting))
            .accessibilityHint("Shows how to start \(waiting).")
            .accessibilityIdentifier("shell-docker-waiting")
            if isStatic {
                chip
            } else {
                chip.popover(isPresented: $store.dockerPopoverPresented.sending(\.dockerPopoverPresentationChanged), arrowEdge: .bottom) {
                    PaletteRoot { DockerTargetPopover(store: store) }
                }
            }
        } else if store.pickerTargetDiffers, let target = store.dockerTarget, let picked = store.currentMachine?.name {
            let chip = Button { store.send(.dockerChipTapped) } label: {
                HStack(spacing: CastleSpace.xs) {
                    Circle().fill(p.orange).frame(width: 6, height: 6).accessibilityHidden(true)
                    Text(">_").font(.system(size: CastleScale.caption, weight: .semibold, design: .monospaced)).fixedSize()
                    // The chip gives way first (EV2-03): the page's count after it keeps its words, the chip's end is cut.
                    Text(Self.short(target.words)).font(.castle(.caption, .medium)).lineLimit(1).truncationMode(.tail)
                }
                .foregroundStyle(p.text2)
                .padding(.horizontal, CastleSpace.s - 2)
                .frame(minHeight: 18)
                .background(Capsule().fill(p.fill))
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
            .fixedSize(horizontal: false, vertical: true)
            .layoutPriority(-1)
            .help(target.isColima ? "docker commands in Terminal go to \(target.words), not \(picked)." : "docker commands in Terminal don't use Colima.")
            .accessibilityLabel(target.isColima ? "docker uses \(target.words)" : "docker commands don't use Colima")
            .accessibilityHint("Shows where docker commands go and how to use \(picked) for them.")
            .accessibilityIdentifier("shell-docker-differs")
            if isStatic {
                chip
            } else {
                chip.popover(isPresented: $store.dockerPopoverPresented.sending(\.dockerPopoverPresentationChanged), arrowEdge: .bottom) {
                    PaletteRoot { DockerTargetPopover(store: store) }
                }
            }
        } else if store.pickerTargetSame, let target = store.dockerTarget {
            // Same machine: the chip says it in words (">_ docker", EV2-04, as before r2-layout), the tooltip whose.
            // Its own element (EV3-04): VoiceOver reads "docker commands use default", like the differs chip's "docker uses work"; the
            // value "default" stays on `shell-machine-picker-docker` (spec shell-S41).
            DockerTag(withWord: true)
                .help("docker commands use \(target.words)")
                .accessibilityElement(children: .ignore)
                .accessibilityAddTraits(.isStaticText)
                .accessibilityLabel(Self.sameLabel(target.words))
                .accessibilityHint("docker commands in Terminal use \(target.words).")
                .accessibilityIdentifier("shell-docker-same")
        }
    }

    /// The chip's words: where docker points, short ("another Docker app (not Colima)" becomes "other app"; "Docker Desktop" and a
    /// machine's name stay), so the page's count after it is never cut (EV2-03).
    /// The same-state chip's accessibility label: "docker commands use default" (EV3-04).
    static func sameLabel(_ words: String) -> String { "docker commands use \(words)" }

    static func short(_ words: String) -> String { words }

    /// The chip's word while docker commands wait for the stopped chosen machine (T7).
    static let waitingWord = "waiting"
}

/// Where docker commands go, readable by id (spec shell-S41: `shell-machine-picker-docker`, value "default"): a 1 pt element in the page
/// area, because inside a toolbar item SwiftUI gives a plain element the item's title and no value. Present while the tag or the chip shows.
struct DockerTargetMarker: View {
    let store: StoreOf<ShellFeature>
    var body: some View {
        if store.pickerTargetDiffers || store.pickerTargetSame, let target = store.dockerTarget {
            Color.clear.frame(width: 1, height: 1)
                .accessibilityElement().accessibilityLabel(target.words).accessibilityValue(target.words)
                .accessibilityHint("docker commands in Terminal use \(target.words).")
                .accessibilityIdentifier("shell-machine-picker-docker")
        }
    }
}

/// The docker chip's popover: the full sentence and "Use <machine> for docker commands".
struct DockerTargetPopover: View {
    let store: StoreOf<ShellFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            if let waiting = store.dockerWaitingFor {
                // T7: "default is stopped. docker commands wait for it." [Start default] (no Use offer: it would fail on a stopped machine).
                Text(DockerTarget.waitingSentence(machine: waiting))
                    .font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("shell-docker-sentence")
                Button("Start \(waiting)") { store.send(.startDockerMachineTapped) }
                    .buttonStyle(.castle(.primary, size: .small))
                    .help("Start \(waiting); docker commands in Terminal go to it again.")
                    .accessibilityIdentifier("shell-docker-start")
            } else if let target = store.dockerTarget, let picked = store.currentMachine?.name {
                Text(Self.sentence(target: target, picked: picked))
                    .font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("shell-docker-sentence")
                Button("Use \(picked) for docker commands") { store.send(.useForDockerTapped(picked)) }
                    .buttonStyle(.castle(.primary, size: .small))
                    .disabled(store.dockerSwitching || !store.pickedCanServeDocker)
                    .help("Make docker commands in Terminal use \(picked).")
                    .accessibilityIdentifier("shell-docker-use")
            }
        }
        .padding(CastleSpace.m)
        .frame(width: 300, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("shell-docker-popover")
    }

    /// "docker commands in Terminal use Docker Desktop, not default. This page shows default's containers."
    static func sentence(target: DockerTarget, picked: String) -> String {
        guard target.isColima else { return "docker commands in Terminal don't use Colima. This page shows what runs on \(picked)." }
        return "docker commands in Terminal use the machine \(target.words), not \(picked). This page shows what runs on \(picked)."
    }
}

/// The picker's row when docker commands go to another Docker app: "Docker Desktop (not Colima)" with [Use <machine>].
private struct OtherDockerRow: View {
    let store: StoreOf<ShellFeature>
    let words: String
    @Environment(\.palette) private var p

    var body: some View {
        HStack(spacing: CastleSpace.s) {
            DockerTag()
            Text("Not Colima")
                .font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail).layoutPriority(1)
            Spacer(minLength: CastleSpace.s)
            if let picked = store.currentMachine?.name, store.pickedCanServeDocker {
                Button("Use") { store.send(.useForDockerTapped(picked)) }
                    .buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                    .help("Make docker commands in Terminal use \(picked).")
                    .accessibilityLabel("Use \(picked) for docker")
                    .accessibilityIdentifier("shell-docker-other-use")
            }
        }
        .padding(.horizontal, CastleSpace.s).frame(minHeight: CastleSpace.controlHeight)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("shell-docker-other")
    }
}
