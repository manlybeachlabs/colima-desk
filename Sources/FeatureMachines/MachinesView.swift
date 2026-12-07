import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Machines page view. On the left the list, on the right the detail of the selected machine.
public struct MachinesView: View {
    let store: StoreOf<MachinesFeature>
    @Environment(\.palette) private var p
    @Environment(\.detailWindow) private var detailWindow

    public init(store: StoreOf<MachinesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            content
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        // OrbStack's one toolbar row: title and count, Refresh over the list; New, the machine's tabs, Start / Stop / Restart, Open in New Window.
        .pageToolbar("Machines", subtitle: store.subtitle, resource: "machines", tabs: detailTabs, newItemWindow: store.detail != nil,
                     listButtons: { refreshButton }, new: { newButton }, actions: { lifecycleButtons })
        .confirmOverlay(isPresented: store.deleting != nil) { deleteDialog }
        .confirmOverlay(isPresented: store.cancelCreating != nil) { cancelCreatingDialog }
        .confirmOverlay(isPresented: store.retryCreating != nil) { retryCreatingDialog }
        .confirmOverlay(isPresented: store.kubernetesNotice != nil) { kubernetesDialog }
        .sheet(item: sheetBinding) { sheet in MachineSheetView(store: sheet) }
        .toast(store.toast)
        .task(id: store.toast) {
            guard store.toast != nil else { return }
            // A cancelled sleep (a newer toast replaced this one) must not dismiss the newer toast.
            guard (try? await Task.sleep(for: .seconds(4))) != nil else { return }
            store.send(.dismissToast)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-machines")
        .onAppear { store.send(.onAppear); store.send(.startWatching) }
        .onDisappear { store.send(.onDisappear) }
    }

    private var newButton: some View {
        Button { store.send(.newMachineTapped) } label: { Image(systemName: "plus") }
            .buttonStyle(ToolbarIconButtonStyle()).keyboardShortcut("n", modifiers: .command).help("New Machine (⌘N)")
            .accessibilityLabel("New Machine").accessibilityIdentifier("machines-new")
    }

    private var refreshButton: some View {
        Button { store.send(.retry) } label: { Image(systemName: "arrow.clockwise") }
            .buttonStyle(ToolbarIconButtonStyle()).help("Refresh")
            .accessibilityLabel("Refresh").accessibilityIdentifier("machines-refresh")
    }

    /// The selected machine's tabs, centred over the detail column (none during a create: its steps show instead).
    private var detailTabs: ToolbarTabs? {
        guard let detail = store.detail, store.state.createFacts(detail.machine.name) == nil else { return nil }
        let tabs = MachineDetailFeature.Tab.allCases
        return ToolbarTabs(tabs.map { .init($0.title, id: "machines-tab-\($0.title.lowercased())") }, selection: tabs.firstIndex(of: detail.tab) ?? 0,
                           id: "machines-tabs") { store.send(.detail(.selectTab(tabs[$0]))) }
    }

    /// Start, or Stop (Force Stop when offered) and Restart, as icon buttons at the toolbar's trailing end; the same ids as before.
    @ViewBuilder private var lifecycleButtons: some View {
        if let machine = store.detail?.machine, store.state.createFacts(machine.name) == nil {
            let busy = store.busy.contains(machine.name) || machine.status.isBusy
            if machine.status == .running {
                if store.forceStopOffered.contains(machine.name) {
                    Button { store.send(.lifecycle(.forceStop, machine.name)) } label: { Image(systemName: "xmark.octagon") }
                        .buttonStyle(ToolbarIconButtonStyle()).disabled(busy).help("Force Stop \(machine.name)")
                        .accessibilityLabel("Force Stop").accessibilityIdentifier("machines-force-stop")
                }
                Button { store.send(.lifecycle(.restart, machine.name)) } label: { Image(systemName: "arrow.clockwise.circle") }
                    .buttonStyle(ToolbarIconButtonStyle()).disabled(busy).help("Restart \(machine.name)")
                    .accessibilityLabel("Restart").accessibilityIdentifier("machines-restart")
                Button { store.send(.lifecycle(.stop, machine.name)) } label: { Image(systemName: "stop.fill") }
                    .buttonStyle(ToolbarIconButtonStyle()).disabled(busy).help("Stop \(machine.name)")
                    .accessibilityLabel("Stop").accessibilityIdentifier("machines-stop")
            } else {
                // While a stop runs, Start stays pressable: it is queued and runs when the stop ends.
                Button { store.send(.lifecycle(.start, machine.name)) } label: { Image(systemName: "play.fill") }
                    .buttonStyle(ToolbarIconButtonStyle(prominent: true))
                    .disabled(busy && !store.state.canQueueStart(machine.name) && store.state.queued[machine.name] == nil)
                    .help("Start \(machine.name)").accessibilityLabel("Start").accessibilityIdentifier("machines-start")
            }
        }
    }

    private var sheetBinding: Binding<StoreOf<MachineSheetFeature>?> {
        Binding(get: { store.scope(state: \.sheet, action: \.sheet.presented) }, set: { if $0 == nil { store.send(.sheet(.dismiss)) } })
    }

    @ViewBuilder
    private var content: some View {
        if store.state.showsTools {
            // First run's list (D-040): what is missing, Install with Homebrew; when Colima is back the page reads again.
            let tools = store.scope(state: \.tools, action: \.tools)
            ToolChecklistView(.page(tools.state), idPrefix: "machines", actions: .page(tools))
                .task { tools.send(.onAppear) }
        } else {
            loadContent
        }
    }

    @ViewBuilder
    private var loadContent: some View {
        switch store.load {
        case .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Loading machines").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityIdentifier("machines-loading")
        case .notInstalled:
            EmptyView()     // the tool list above
        case let .failed(error):
            ErrorScreen(title: "Machines cannot be read", sentence: Sentences.ended(error.message + (error.recovery.map { ". \($0)" } ?? "")),
                        details: error.message, id: "machines-error") { store.send(.retry) }
        case .loaded where store.state.rows.isEmpty:
            emptyPage
        case .loaded:
            if !detailWindow, let line = store.state.useForDockerLine, let name = store.useForDocker {
                useForDockerBanner(line, name: name)
            }
            HStack(alignment: .top, spacing: 0) {
                // An item's own window (Open in New Window, parity C11): the detail alone.
                if !detailWindow {
                    MachinesListView(store: store).frame(width: 352)
                    Rectangle().fill(p.sep).frame(width: 0.5)
                }
                if let name = store.selectedMachine, let facts = store.state.createFacts(name) {
                    // A create: its steps until the machine runs, never the Info table of a machine that does not exist yet (T4).
                    MachineCreatingView(store: store, name: name, facts: facts)
                } else if let name = store.selectedMachine, let progress = store.state.kubernetesRestart(name) {
                    // Restarting to turn Kubernetes on or off: the real steps here; the other pages show one calm line (T3).
                    MachineRestartingView(name: name, progress: progress)
                } else if let detail = store.scope(state: \.detail, action: \.detail) {
                    MachineDetailView(store: detail, page: store)
                } else {
                    Text("Select a machine").font(.castle(.body)).foregroundStyle(p.text2).frame(maxWidth: .infinity, maxHeight: .infinity)
                        .accessibilityIdentifier("machines-detail-empty")
                }
            }
        }
    }

    /// No machine yet: what a Colima machine is against Docker Desktop and OrbStack, and the one-click default machine (T1, D-037).
    private var emptyPage: some View {
        VStack(spacing: CastleSpace.m) {
            Image(systemName: "server.rack").font(.system(size: 28, weight: .regular)).foregroundStyle(p.text2)
                .frame(width: 44, height: 44).background(p.fill, in: RoundedRectangle(cornerRadius: 10))
                .accessibilityHidden(true)
            Text("No machines yet").font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                .accessibilityIdentifier("machines-empty-title")
            Text(MachinesFeature.emptyLine)
                .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 460).accessibilityIdentifier("machines-empty-line")
            HStack(spacing: CastleSpace.s) {
                Button("Customize…") { store.send(.customizeDefaultTapped) }.buttonStyle(.castle(.secondary)).accessibilityIdentifier("machines-empty-customize")
                Button("Create Default Machine") { store.send(.createDefaultTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                    .disabled(store.engine.blocked).help(store.engine.blockedReason ?? "Create the recommended machine")
                    .accessibilityIdentifier("machines-empty-create")
            }
            Text(store.engine.caption(hostMemoryBytes: store.hostMemoryBytes)).font(.castle(.caption)).foregroundStyle(p.text2)
                .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("machines-empty-caption")
            if let reason = store.engine.blockedReason {
                // Why Create is off (EV2-08).
                Text(reason).font(.castle(.caption)).foregroundStyle(p.text).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("machines-empty-create-reason")
            }
            // The engine before create, one line with an (i); Apple Virtualization one click away (D-039).
            EngineLineView(store: store.scope(state: \.engine, action: \.engine), idPrefix: "machines-empty-engine")
        }
        .task { if store.engine.capability == nil { store.send(.engine(.load(refresh: false))) } }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-empty")
    }

    /// "default is running. docker commands in Terminal don't use Colima." [Not now] [Use default] (T9)
    private func useForDockerBanner(_ line: String, name: String) -> some View {
        HStack(spacing: CastleSpace.s) {
            Image(systemName: "apple.terminal").foregroundStyle(p.accent).accessibilityHidden(true)
            Text(line).font(.castle(.body)).foregroundStyle(p.text).lineLimit(2).accessibilityIdentifier("machines-use-for-docker-line")
            Spacer(minLength: CastleSpace.s)
            Button("Not now") { store.send(.keepDockerTapped) }.help("Keep docker commands where they go. Settings or the toolbar can still switch.").buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                .accessibilityIdentifier("machines-keep-docker")
            Button("Use \(name)") { store.send(.useForDockerTapped) }.buttonStyle(.castle(.primary, size: .small)).fixedSize()
                .accessibilityIdentifier("machines-use-for-docker-button")
        }
        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s)
        .background(p.accentSoft)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-use-for-docker")
    }

    @ViewBuilder
    private var cancelCreatingDialog: some View {
        if let name = store.cancelCreating {
            ConfirmDialog("Stop creating \(name)?", message: "The partly made machine is deleted.", confirmTitle: "Stop and Delete",
                          cancelTitle: "Keep Creating", isDestructive: true, id: "machines-creating-cancel-dialog",
                          confirm: { store.send(.createCancelConfirmed) }, cancel: { store.send(.createCancelKept) })
        }
    }

    /// The one notice before Kubernetes turns on or off (T2, T4), from the Info row.
    @ViewBuilder
    private var kubernetesDialog: some View {
        if let notice = store.kubernetesNotice {
            ConfirmDialog(notice.title, message: notice.message, confirmTitle: notice.confirmTitle, id: notice.dialogID("machines"),
                          confirm: { store.send(.kubernetesNoticeConfirmed) }, cancel: { store.send(.kubernetesNoticeCancelled) })
        }
    }

    @ViewBuilder
    private var retryCreatingDialog: some View {
        if let name = store.retryCreating {
            ConfirmDialog("Delete the partly made \(name) and try again?", message: "Colima left part of the machine behind; it is deleted first.",
                          confirmTitle: "Delete and Try Again", isDestructive: true, id: "machines-creating-retry-dialog",
                          confirm: { store.send(.createRetryConfirmed) }, cancel: { store.send(.createRetryKept) })
        }
    }

    @ViewBuilder
    private var deleteDialog: some View {
        if let request = store.deleting {
            ConfirmDialog("Delete \(request.name)?",
                          message: "The machine and its virtual disk are removed. Containers inside it stop existing; images and volumes stay in the data disk unless you delete that too." + (store.state.deleteDockerLine(request.name) ?? ""),
                          confirmTitle: "Delete", isDestructive: true,
                          checkbox: ConfirmCheckbox("Also delete its data", isOn: request.withData) { store.send(.setDeleteWithData($0)) },
                          id: "machines-delete-dialog",
                          confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
        }
    }
}
