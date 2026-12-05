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
    public static let sidebarMin: CGFloat = 168
    public static let sidebarIdeal: CGFloat = 168
    public static let sidebarMax: CGFloat = 168
    /// The width of the machine picker's list.
    public static let pickerWidth: CGFloat = 300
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

    private var split: some View {
        NavigationSplitView(columnVisibility: Binding(get: { store.sidebarVisible ? .all : .detailOnly },
                                                      set: { store.send(.sidebarVisibilityChanged($0 != .detailOnly)) })) {
            ShellSidebar(store: store)
                .navigationSplitViewColumnWidth(min: ShellWindow.sidebarMin, ideal: ShellWindow.sidebarIdeal, max: ShellWindow.sidebarMax)
                .toolbar(removing: .sidebarToggle)
        } detail: {
            detail(store.selection)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .toolbar {
                    if !store.sidebarVisible {
                        ToolbarItem(placement: .navigation) { ShowSidebarButton(store: store) }
                    }
                    ToolbarItem(placement: .navigation) { MachinePicker(store: store) }
                }
        }
        .navigationSplitViewStyle(.balanced)
    }
}

/// The window drawn without AppKit (an offscreen render has no split view and no toolbar): the same sidebar, a title band with the picker, the page.
private struct StaticShell<Detail: View>: View {
    let store: StoreOf<ShellFeature>
    let detail: (SidebarItem) -> Detail
    @Environment(\.palette) private var p

    var body: some View {
        HStack(spacing: 0) {
            if store.sidebarVisible {
                ShellSidebar(store: store)
                    .padding(.top, ShellWindow.titleBand)
                    .frame(width: ShellWindow.sidebarIdeal)
                    .frame(maxHeight: .infinity)
                    .background(p.sidebar)
                Rectangle().fill(p.sep).frame(width: 1)
            }
            VStack(spacing: 0) {
                HStack(spacing: CastleSpace.s) {
                    if !store.sidebarVisible { ShowSidebarButton(store: store) }
                    MachinePicker(store: store)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, CastleSpace.l)
                .frame(height: ShellWindow.titleBand)
                .background(p.page)
                detail(store.selection)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            .overlay(alignment: .topLeading) {
                if store.pickerPresented {
                    MachinePickerList(store: store)
                        .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.card))
                        .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(p.sep))
                        .shadow(color: p.scrim, radius: CastleSpace.m, y: CastleSpace.xs)
                        .padding(.top, ShellWindow.titleBand - CastleSpace.xs)
                        .padding(.leading, CastleSpace.l)
                }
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
            HStack {
                Spacer(minLength: 0)
                HideSidebarButton { store.send(.hideSidebarTapped) }
                    .accessibilityIdentifier("shell-hide-sidebar")
            }
            .padding(.horizontal, CastleSpace.s)
            CastleScroll {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(SidebarGroup.allCases, id: \.self) { group in
                        SectionHeader(group.title)
                        ForEach(group.items, id: \.self) { row($0) }
                    }
                }
                .padding(.horizontal, CastleSpace.s)
            }
            row(.settings)
                .padding(CastleSpace.s)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sidebar")
    }

    private func row(_ item: SidebarItem) -> some View {
        SidebarRow(item.title, symbol: item.symbol, badge: store.state.badge(item), selected: store.selection == item) {
            store.send(.sidebarSelected(item))
        }
        .help("\(item.title) (⌘\(item.shortcutKey))")
        .accessibilityIdentifier("sidebar-\(item.rawValue)")
    }
}

/// The button that brings the folded sidebar back (in the title row while the sidebar is folded).
private struct ShowSidebarButton: View {
    let store: StoreOf<ShellFeature>
    var body: some View {
        Button { store.send(.showSidebarTapped) } label: { Image(systemName: "sidebar.leading") }
            .buttonStyle(.castle(.plain, size: .controlIcon))
            .help("Show Sidebar")
            .accessibilityLabel("Show Sidebar")
            .accessibilityIdentifier("shell-show-sidebar")
    }
}

// MARK: - Machine picker

/// The machine picker in the title row: the chosen machine with its state dot; pressing it opens the list of machines.
struct MachinePicker: View {
    @Bindable var store: StoreOf<ShellFeature>
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        let button = Button { store.send(.pickerTapped) } label: { label }
            .buttonStyle(.castle(.secondary, size: .small))
            .help("The machine the Docker and Kubernetes pages show")
            .accessibilityLabel("Machine")
            .accessibilityValue(store.pickerTitle)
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
        case .loaded: store.currentMachine?.status.tone ?? .gray
        }
    }

    private var label: some View {
        HStack(spacing: CastleSpace.s) {
            StatusDot(tone)
            Text(store.pickerTitle).lineLimit(1).truncationMode(.tail).frame(maxWidth: ShellWindow.pickerLabelMaxWidth, alignment: .leading).fixedSize()
            Image(systemName: "chevron.down").font(.castle(.caption, .semibold))
        }
    }
}

/// The open picker: every machine with its state dot and state word, then Manage Machines; or what to do when there is none.
struct MachinePickerList: View {
    let store: StoreOf<ShellFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text("Machines").font(.castle(.caption, .semibold)).foregroundStyle(p.text2)
                .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.xs)
                .accessibilityAddTraits(.isHeader)
            content
            Rectangle().fill(p.sep).frame(height: 1).padding(.vertical, CastleSpace.xs)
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
                        ForEach(store.machines) { machine in
                            MachineRow(machine: machine, chosen: machine.name == store.selectedMachine) { store.send(.machinePicked(machine.name)) }
                                .accessibilityIdentifier("shell-machine-\(machine.name)")
                        }
                    }
                }
                .frame(maxHeight: ShellWindow.pickerMaxListHeight)
                .fixedSize(horizontal: false, vertical: store.machines.count <= 8)
            }
        }
    }
}

/// One machine in the picker: state dot, name (cut at the end), state word, a check on the chosen one.
private struct MachineRow: View {
    let machine: Machine
    let chosen: Bool
    let action: () -> Void
    @Environment(\.palette) private var p
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.s) {
                StatusDot(machine.status.tone)
                Text(machine.name).font(.castle(.body, chosen ? .semibold : .regular)).foregroundStyle(p.text).lineLimit(1).truncationMode(.tail)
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
        .accessibilityValue(machine.status.word)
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
