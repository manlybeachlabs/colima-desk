import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Activity Monitor page view: a table of machines and their running containers, and the totals under it.
public struct MonitorView: View {
    @Bindable var store: StoreOf<MonitorFeature>
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    public init(store: StoreOf<MonitorFeature>) {
        self.store = store
    }

    public var body: some View {
        // One toolbar row, as every other page (OrbStack's): the title and the picker's subtitle over the page, the buttons at the trailing
        // end; no title row of its own under the toolbar.
        content
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .pageToolbar("Activity Monitor", subtitle: subtitle, resource: "monitor", subtitleID: "monitor-subtitle", newItemWindow: false,
                     actions: { controls })
        .confirmOverlay(isPresented: store.pendingStop != nil) {
            ConfirmDialog(MonitorWords.stopTitle(store.pendingStop), message: MonitorWords.stopMessage(store.pendingStop),
                          confirmTitle: "Stop", isDestructive: true, id: "monitor-stop-dialog",
                          confirm: { store.send(.stopConfirmed) }, cancel: { store.send(.stopCancelled) })
        }
        .toast(store.toast)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-monitor")
        .background {
            // The page's shortcuts (the same as its menu commands in Commands.swift).
            Group {
                Button("Pause") { store.send(.pauseToggled) }.keyboardShortcut("p", modifiers: [.command, .option])
                Button("Refresh") { store.send(.refreshTapped) }.keyboardShortcut("r", modifiers: [.command, .option])
                Button("Open") { store.send(.openTapped) }.keyboardShortcut("o", modifiers: [.command, .option])
            }
            .opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
        }
        .task { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
        .focusable()
        .focusEffectDisabled()
        .onKeyPress(.upArrow) { store.send(.moveSelection(-1)); return .handled }
        .onKeyPress(.downArrow) { store.send(.moveSelection(1)); return .handled }
        .onKeyPress(.return) {
            guard store.selection != nil else { return .ignored }
            store.send(.openTapped)
            return .handled
        }
    }

    private var subtitle: String? {
        guard case .loaded = store.phase else { return nil }
        let totals = store.totals
        return "\(totals.machines) \(totals.machines == 1 ? "machine" : "machines") running · \(totals.containers) \(totals.containers == 1 ? "container" : "containers")"
    }

    /// The toolbar's glass icon buttons, as on the other pages (OrbStack's Activity Monitor toolbar).
    @ViewBuilder private var controls: some View {
        Button { store.send(.openTapped) } label: { Image(systemName: "arrow.up.forward.app") }
            .buttonStyle(ToolbarIconButtonStyle()).disabled(store.openRequest == nil)
            .help("Open (⌥⌘O)").accessibilityLabel("Open").accessibilityIdentifier("monitor-open")
        Button { store.send(.refreshTapped) } label: { Image(systemName: "arrow.clockwise") }
            .buttonStyle(ToolbarIconButtonStyle())
            .help("Refresh (⌥⌘R)").accessibilityLabel("Refresh").accessibilityIdentifier("monitor-refresh")
        Button { store.send(.pauseToggled) } label: { Image(systemName: store.paused ? "play.fill" : "pause.fill") }
            .buttonStyle(ToolbarIconButtonStyle(prominent: store.paused))
            .help(store.paused ? "Resume (⌥⌘P)" : "Pause (⌥⌘P)").accessibilityLabel(store.paused ? "Resume" : "Pause")
            .accessibilityValue(store.paused ? "Paused" : "Live").accessibilityIdentifier("monitor-pause")
        // OrbStack's two Activity Monitor buttons (parity A1): Update Frequency, then Stop for the selected row.
        Menu {
            ForEach(MonitorFrequency.allCases, id: \.self) { frequency in
                Toggle(frequency.title, isOn: Binding(get: { store.frequency == frequency }, set: { _ in store.send(.frequencyChosen(frequency)) }))
                    .accessibilityIdentifier("monitor-frequency-\(frequency.rawValue)")
            }
        } label: {
            ToolbarMenuLabel("clock.arrow.circlepath")
        }
        .menuStyle(.button).menuIndicator(.hidden).buttonStyle(ToolbarIconButtonStyle(menu: true)).fixedSize()
        .help("Update Frequency").accessibilityLabel("Update Frequency").accessibilityValue(store.frequency.title)
        .accessibilityIdentifier("monitor-frequency")
        Button { store.send(.stopTapped) } label: { Image(systemName: "xmark.circle") }
            .buttonStyle(ToolbarIconButtonStyle()).disabled(store.stopTarget == nil || store.stopping != nil)
            .help(store.stopTarget.map { "Stop \($0.name)" } ?? "Stop").accessibilityLabel("Stop").accessibilityIdentifier("monitor-stop")
    }

    @ViewBuilder private var content: some View {
        if store.showsEngineOff {
            // Nothing runs: the one engine-off state, centred in the page (T12, T1).
            EngineOffPage(engine: store.engine, noun: "activity", idPrefix: "monitor") { store.send(.engineOff($0)) }
        } else {
            phaseContent
        }
    }

    @ViewBuilder private var phaseContent: some View {
        switch store.phase {
        case .loading:
            DelayedLoading(noun: "machines", id: "monitor-loading")
        case let .failed(error):
            ErrorScreen(title: "Can't read the machines", sentence: Sentences.ended(error.message), details: error.recovery.map { "\(error.message). \($0)" } ?? error.message, id: "monitor-error") {
                store.send(.retryTapped)
            }
        case .loaded:
            if store.machines.isEmpty {
                EmptyListView(title: "Nothing is running", sentence: "Start a machine and its containers show up here.")
                    .accessibilityIdentifier("monitor-empty")
            } else {
                table
            }
        }
    }

    private var table: some View {
        VStack(spacing: 0) {
            headerRow
            Divider().overlay(p.sep)
            CastleScroll {
                rowsStack
            }
            Divider().overlay(p.sep)
            TotalsLine(totals: store.totals)
        }
    }

    /// Lazy on screen (200 rows scroll); a plain stack in an offscreen render, which lays out nothing lazily.
    @ViewBuilder private var rowsStack: some View {
        if isStatic { VStack(spacing: 0) { rowItems } } else { LazyVStack(spacing: 0) { rowItems } }
    }

    @ViewBuilder private var rowItems: some View {
        ForEach(store.rows) { row in
            MachineRows(store: store, row: row)
        }
        if store.runningCount == 0 {
            QuietNote("Nothing is running. Start a machine and its containers show up here.")
                .padding(.horizontal, CastleSpace.pageMargin).padding(.vertical, CastleSpace.m).accessibilityIdentifier("monitor-all-stopped")
        }
    }

    private var headerRow: some View {
        HStack(spacing: 0) {
            ForEach(MonitorColumn.allCases, id: \.self) { column in
                Button { store.send(.headerTapped(column)) } label: {
                    HStack(spacing: 3) {
                        Text(column.title).font(.castle(.caption, .semibold)).foregroundStyle(store.sort?.column == column ? p.text : p.text2)
                        if let sort = store.sort, sort.column == column {
                            Image(systemName: sort.ascending ? "chevron.up" : "chevron.down").font(.system(size: CastleScale.caption - 2, weight: .bold)).foregroundStyle(p.text2)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: column == .name ? .leading : .trailing)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .frame(width: MonitorLayout.width(column))
                .frame(maxWidth: column == .name ? .infinity : nil)
                .accessibilityIdentifier("monitor-header-\(column.rawValue)")
                .accessibilityLabel(headerLabel(column))
            }
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.vertical, CastleSpace.s)
    }

    private func headerLabel(_ column: MonitorColumn) -> String {
        guard let sort = store.sort, sort.column == column else { return "Sort by \(column.title)" }
        return "\(column.title), sorted \(sort.ascending ? "ascending" : "descending")"
    }
}

/// The Stop question's words (destructive actions ask, synthesis §5).
enum MonitorWords {
    static func stopTitle(_ target: MonitorStopTarget?) -> String {
        "Stop \(target?.name ?? "")?"
    }

    static func stopMessage(_ target: MonitorStopTarget?) -> String {
        switch target {
        case .machine?: "Its containers stop too, and docker commands that use it stop working until you start it again."
        case .container?, nil: "The container stops; start it again from Containers."
        }
    }
}

enum MonitorLayout {
    static func width(_ column: MonitorColumn) -> CGFloat? {
        switch column {
        case .name: nil
        case .cpu: 76
        case .memory: 100
        case .network: 96
        case .disk: 96
        }
    }
}

enum MonitorFormat {
    static func cpu(_ value: Double) -> String { PlainSize.number(value, fractionDigits: 1) + "%" }
    static func memory(_ bytes: Int64) -> String { MemoryText.figure(bytes) }
    static func speed(_ value: Double) -> String { value < 1 ? "0 KB/s" : PlainSize.speed(value) }
}

private struct MachineRows: View {
    @Bindable var store: StoreOf<MonitorFeature>
    let row: MonitorMachineRow

    var body: some View {
        let folded = store.folded.contains(row.id)
        FigureRow(
            store: store, id: MonitorRowID.machine(row.id), idSuffix: "machine-\(row.id)", name: row.machine.name, indent: 0, symbol: "server.rack", figures: row.figures,
            quiet: row.machine.status != .running, chevron: row.containers.isEmpty ? nil : folded
        ) { store.send(.foldToggled(row.id)) }
        if !folded {
            ForEach(row.containers) { container in
                FigureRow(store: store, id: MonitorRowID.container(machine: row.id, id: container.id), idSuffix: "container-\(row.id)-\(container.id.prefix(12))", name: container.name, indent: 1,
                          symbol: "shippingbox", figures: container.figures, quiet: false, chevron: nil) {}
            }
        }
    }
}

private struct FigureRow: View {
    @Bindable var store: StoreOf<MonitorFeature>
    @Environment(\.palette) private var p
    let id: String
    let idSuffix: String
    let name: String
    let indent: Int
    let symbol: String
    let figures: MonitorFigures?
    let quiet: Bool
    /// nil: no fold arrow; true: folded.
    let chevron: Bool?
    let toggle: () -> Void

    var body: some View {
        let selected = store.selection == id
        let ink: Color = quiet ? p.text3 : p.text
        HStack(spacing: 0) {
            // The fold arrow is its own button; everything else in the row is one button, so the row takes focus, AXPress selects it
            // and Return (or a double click) opens it.
            Group {
                if let chevron {
                    Button(action: toggle) {
                        Image(systemName: chevron ? "chevron.right" : "chevron.down").font(.system(size: CastleScale.caption, weight: .semibold))
                            .foregroundStyle(p.text2).frame(width: 16, height: 20).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("monitor-fold-\(idSuffix.dropFirst("machine-".count))").accessibilityLabel(chevron ? "Show containers" : "Hide containers")
                } else {
                    Color.clear.frame(width: 16, height: 20)
                }
            }
            .padding(.leading, CGFloat(indent) * CastleSpace.xl).padding(.trailing, CastleSpace.s)
            Button { store.send(.rowSelected(id)) } label: {
                HStack(spacing: 0) {
                    HStack(spacing: CastleSpace.s) {
                        Image(systemName: symbol).font(.system(size: CastleScale.body)).foregroundStyle(p.text2).frame(width: 18)
                        Text(name).font(.castle(.body, indent == 0 ? .medium : .regular)).foregroundStyle(ink).lineLimit(1).truncationMode(.middle)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    figure(.cpu, figures.map { MonitorFormat.cpu($0.cpu) }, ink)
                    figure(.memory, figures.map { MonitorFormat.memory($0.memoryBytes) }, ink)
                    figure(.network, figures.map { MonitorFormat.speed($0.networkBytesPerSecond) }, ink)
                    figure(.disk, figures.map { MonitorFormat.speed($0.diskBytesPerSecond) }, ink)
                }
                .frame(minHeight: CastleSpace.xxl).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .simultaneousGesture(TapGesture(count: 2).onEnded { store.send(.rowSelected(id)); store.send(.openTapped) })
            .accessibilityLabel(name)
            .accessibilityIdentifier("monitor-row-\(idSuffix)")
            .accessibilityAddTraits(selected ? [.isSelected] : [])
        }
        .padding(.horizontal, CastleSpace.pageMargin)
        .background(selected ? p.rowSelected : Color.clear)
        .overlay(alignment: .leading) { if selected { Rectangle().fill(p.accent).frame(width: 3) } }
    }

    private func figure(_ column: MonitorColumn, _ text: String?, _ ink: Color) -> some View {
        Text(text ?? "–").font(.castle(.body)).monospacedDigit().foregroundStyle(text == nil ? p.text3 : ink).lineLimit(1)
            .frame(width: MonitorLayout.width(column), alignment: .trailing)
    }
}

private struct TotalsLine: View {
    @Environment(\.palette) private var p
    let totals: MonitorTotals

    var body: some View {
        HStack(spacing: CastleSpace.l) {
            Text("Total").font(.castle(.caption, .semibold)).foregroundStyle(p.text2)
            Spacer(minLength: 0)
            item("CPU", MonitorFormat.cpu(totals.cpu))
            item("Memory", MonitorFormat.memory(totals.memoryBytes) + (totals.memoryLimitBytes > 0 ? " of " + MonitorFormat.memory(totals.memoryLimitBytes) : ""))
            item("Network", MonitorFormat.speed(totals.networkBytesPerSecond))
            item("Disk", MonitorFormat.speed(totals.diskBytesPerSecond))
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.vertical, CastleSpace.s)
        .accessibilityElement(children: .combine).accessibilityIdentifier("monitor-totals")
    }

    private func item(_ title: String, _ value: String) -> some View {
        HStack(spacing: 4) {
            Text(title).font(.castle(.caption)).foregroundStyle(p.text3)
            Text(value).font(.castle(.caption, .medium)).monospacedDigit().foregroundStyle(p.text)
        }
    }
}
