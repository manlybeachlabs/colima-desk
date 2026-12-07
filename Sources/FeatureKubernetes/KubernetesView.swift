import CastleDesign
import ComposableArchitecture
import DeskKit
import DeskTerminal
import SwiftUI

/// The Kubernetes page view: Pods and Services of the selected machine.
public struct KubernetesView: View {
    @Bindable var store: StoreOf<KubernetesFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<KubernetesFeature>) {
        self.store = store
    }

    public var body: some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(p.page)
            .confirmOverlay(isPresented: store.pendingDelete != nil) {
                ConfirmDialog("Delete pod \(store.pendingDelete.map { Self.name(of: $0) } ?? "")?",
                              message: "The pod is removed from the cluster. Its controller may start a new one.",
                              confirmTitle: "Delete", isDestructive: true, id: "kubernetes-delete-dialog",
                              confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
            }
            .confirmOverlay(isPresented: turnOnAsking != nil) {
                // The one notice, the same words as the Machines Edit sheet and Info row (T2, T4).
                let notice = KubernetesNotice(machine: turnOnAsking ?? "the machine", turningOn: !store.turningOff)
                ConfirmDialog(notice.title, message: notice.message, confirmTitle: notice.confirmTitle,
                              id: store.turningOff ? "kubernetes-turn-off-dialog" : "kubernetes-turn-on-dialog",
                              confirm: { store.send(.turnOnConfirmed) }, cancel: { store.send(.turnOnCancelled) })
            }
            .toast(store.toast)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("page-kubernetes")
            .onAppear { store.send(.onAppear) }
            .onDisappear { store.send(.onDisappear) }
            .onChange(of: store.engine) { store.send(.engineChanged) }
    }

    /// The machine Turn On asks about, while it asks.
    private var turnOnAsking: String? {
        if case let .asking(machine) = store.turnOn { return machine }
        return nil
    }

    static func name(of id: String) -> String { id.split(separator: "/", maxSplits: 1).last.map(String.init) ?? id }

    /// The page title is the sidebar row that opened it ("Pods" or "Services"), like the other list pages.
    private var title: String { store.section == .pods ? "Pods" : "Services" }
    static let listWidth: CGFloat = 352

    /// What the engine-off line names: "pods" or "services".
    private var noun: String { store.section == .pods ? "pods" : "services" }

    @ViewBuilder private var content: some View {
        if let turnOn = store.turnOn, turnOn.isBusy {
            let machine = turnOn.machine
            // Turn On runs: the machine restarts with Kubernetes; its steps show here in place (never the plain engine-off "Starting…").
            TurnOnProgress(machine: machine, turningOff: store.turningOff, progress: store.engine.machine == machine ? store.engine.progress : nil)
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        } else if EngineUnavailable.showsEngineOff(store.engine, hasAnswer: store.hasAnswer) {
            // The one engine-off state (T12), centred in the page; nothing while the shell does not know yet.
            EngineOffPage(engine: store.engine, noun: noun, idPrefix: store.section.rawValue) { store.send(.engineOff($0)) }
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        } else {
            loadContent
        }
    }

    @ViewBuilder private var loadContent: some View {
        switch store.load {
        case .idle:
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityHidden(true)
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        case .loading:
            DelayedLoading(noun: noun, id: "kubernetes-loading")
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        case .off:
            // Centred in the page (never in the list column), like the engine-off state. Turn On works in place (asks, then edits the machine).
            KubernetesOffView(store: store)
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        case let .failed(error) where error.code == .machineNotRunning:
            EmptyListView(title: store.machineStopping ? "Stopping…" : "Machine is stopped",
                          sentence: store.machineStopping ? "\(store.machine ?? "The machine") is shutting down. Its pods and services show again when it is started."
                                                          : "Start \(store.machine ?? "the machine") to see its pods and services.", button: "Open Machines") {
                store.send(.openMachinesTapped)
            }
            .accessibilityIdentifier(store.machineStopping ? "kubernetes-machine-stopping" : "kubernetes-machine-stopped")
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        case let .failed(error):
            ErrorScreen(title: "Kubernetes could not be read", sentence: error.message, details: error.recovery, id: "kubernetes-error") { store.send(.reload) }
                .pageToolbar(title, subtitle: nil, resource: store.section.rawValue)
        case .loaded:
            loaded
        }
    }

    /// The list and the detail under the one toolbar row: title and "3 in default" (after the machine picker), Sort & Filter and Refresh over
    /// the list; the pod's tabs centred and Delete at the trailing end; the namespace menu above the list. No close button: Esc or a click on
    /// the list's empty space clears the selection.
    private var loaded: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                namespaceRow.padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.s).padding(.bottom, CastleSpace.s)
                list
            }
            .frame(width: Self.listWidth)
            .overlay(alignment: .bottomTrailing) {
                if hasSelection {
                    Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Clear selection")
                        .accessibilityAddTraits(.isButton).accessibilityAction { clearSelection() }
                        .accessibilityIdentifier("kubernetes-clear-selection")
                }
            }
            .background {
                if hasSelection {
                    Button("") { clearSelection() }.keyboardShortcut(.cancelAction).opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
                }
            }
            Rectangle().fill(p.sep).frame(width: 0.5)
            detail.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .pageToolbar(title, subtitle: toolbarSubtitle, resource: store.section.rawValue, tabs: podTabs, newItemWindow: false,
                     listButtons: { toolbar }, actions: { podActions })
    }

    private var hasSelection: Bool { store.section == .pods ? store.podDetail != nil : store.serviceDetail != nil }
    private func clearSelection() { store.send(store.section == .pods ? .selectPod(nil) : .selectService(nil)) }

    /// "3 in default": the subtitle without the page's name (the title says it; the picker says the machine).
    private var toolbarSubtitle: String { store.subtitle.components(separatedBy: " · ").dropFirst().joined(separator: " · ") }

    private var podTabs: ToolbarTabs? {
        guard store.section == .pods, store.podDetail != nil else { return nil }
        let tabs = KubernetesFeature.PodTab.allCases
        let ids = ["kubernetes-info", "kubernetes-logs", "kubernetes-terminal", "kubernetes-stats"]
        return ToolbarTabs(tabs.indices.map { .init(["Info", "Logs", "Terminal", "Stats"][$0], id: ids[$0]) }, selection: tabs.firstIndex(of: store.podTab) ?? 0,
                           id: "kubernetes-tabs") { store.send(.setPodTab(tabs[$0])) }
    }

    @ViewBuilder private var podActions: some View {
        if store.section == .pods, store.podDetail != nil {
            Button { store.send(.deleteTapped) } label: { Image(systemName: "trash") }
                .buttonStyle(ToolbarIconButtonStyle()).help("Delete Pod…").accessibilityLabel("Delete").accessibilityIdentifier("kubernetes-delete")
        }
    }

    @ViewBuilder private var detail: some View {
        if let pod = store.podDetail, store.section == .pods {
            PodDetail(store: store, pod: pod).padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.m)
        } else if let service = store.serviceDetail, store.section == .services {
            ServiceDetail(store: store, service: service).padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.m)
        } else {
            Text("No Selection").font(.castle(.body)).foregroundStyle(p.text2).frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("kubernetes-no-selection")
        }
    }

    private var toolbar: some View {
        HStack(spacing: 0) {
            if store.section == .pods { sortFilterMenu }
            Button { store.send(.reload) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(ToolbarIconButtonStyle()).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("kubernetes-refresh")
            // Kubernetes off where it was turned on (T4): asks first, like Turn On.
            Button { store.send(.turnOffTapped) } label: { Image(systemName: "power") }
                .buttonStyle(ToolbarIconButtonStyle()).help("Turn Off Kubernetes for \(store.machine ?? "this machine")…")
                .accessibilityLabel("Turn Off Kubernetes").accessibilityIdentifier("kubernetes-turn-off")
        }
    }

    private var namespaceRow: some View {
        HStack(spacing: CastleSpace.s) {
            Menu {
                Button("All namespaces") { store.send(.setNamespace(nil)) }
                Divider()
                ForEach(store.namespaces, id: \.self) { ns in Button(ns) { store.send(.setNamespace(ns)) } }
            } label: {
                Text(store.namespace ?? "All namespaces").lineLimit(1)
            }
            .menuStyle(.button).buttonStyle(.castle(.secondary)).fixedSize()
            .accessibilityLabel("Namespace").accessibilityValue(store.namespace ?? "All namespaces").accessibilityIdentifier("kubernetes-namespace")
            Spacer(minLength: 0)
        }
    }

    /// Sort & Filter (OrbStack's list menu): the order of the pods and running only or all.
    private var sortFilterMenu: some View {
        Menu {
            Section("Sort By") {
                ForEach(KubernetesFeature.PodSort.allCases, id: \.self) { sort in
                    Toggle(sort.title, isOn: Binding(get: { store.podSort == sort }, set: { if $0 { store.send(.setPodSort(sort)) } }))
                }
            }
            Section("Show") {
                ForEach(KubernetesFeature.PodFilter.allCases, id: \.self) { filter in
                    Toggle(filter.title, isOn: Binding(get: { store.podFilter == filter }, set: { if $0 { store.send(.setPodFilter(filter)) } }))
                }
            }
        } label: {
            ToolbarMenuLabel(store.podFilter == .all ? "line.3.horizontal.decrease.circle" : "line.3.horizontal.decrease.circle.fill")
        }
        .menuStyle(.button).buttonStyle(ToolbarIconButtonStyle(menu: true)).menuIndicator(.hidden).fixedSize()
        .help("Sort & Filter")
        .accessibilityLabel("Sort & Filter")
        .accessibilityValue("\(store.podSort.title), \(store.podFilter.title)")
        .accessibilityIdentifier("kubernetes-sort-filter")
    }

    @ViewBuilder private var list: some View {
        switch store.section {
        case .pods:
            if store.visiblePods.isEmpty, store.podFilter == .running, store.pods.contains(where: { store.namespace == nil || $0.namespace == store.namespace }) {
                EmptyListView(title: "No running pods", sentence: "Every pod here is pending, failing or done.", button: "Show All Pods") { store.send(.setPodFilter(.all)) }
                    .accessibilityIdentifier("kubernetes-empty-running")
            } else if store.visiblePods.isEmpty { EmptyListView(title: "No pods here", sentence: "This namespace has no pods.").accessibilityIdentifier("kubernetes-empty") }
            else { PodsList(store: store) }
        case .services:
            if store.visibleServices.isEmpty { EmptyListView(title: "No services here", sentence: "This namespace has no services.").accessibilityIdentifier("kubernetes-empty") }
            else { ServicesList(store: store) }
        }
    }
}

// MARK: Tabs (DS-REQUEST: CastleTabBar buttons carry no accessibility ids; same look, with ids)

struct KubeTabs: View {
    @Environment(\.palette) private var p
    let items: [(title: String, id: String)]
    let selection: Int
    let onSelect: (Int) -> Void

    var body: some View {
        HStack {
            HStack(spacing: 1) {
                ForEach(items.indices, id: \.self) { index in
                    let chosen = index == selection
                    Button { onSelect(index) } label: {
                        Text(items[index].title).font(.castle(.body, .medium)).foregroundStyle(chosen ? p.text : p.text2)
                            .padding(.horizontal, CastleSpace.m).frame(minHeight: 26)
                            .background { if chosen { Capsule().fill(p.segmentChosen).shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5) } }
                            .contentShape(Capsule())
                    }
                    .buttonStyle(.plain).focusEffectDisabled()
                    .accessibilityLabel(items[index].title).accessibilityAddTraits(chosen ? .isSelected : []).accessibilityIdentifier(items[index].id)
                }
            }
            .padding(2).background(Capsule().fill(p.fill))
            Spacer()
        }
    }
}

// MARK: Lists

private enum Column {
    static let status: CGFloat = 142
    static let age: CGFloat = 32
}

private struct RowButton<Content: View>: View {
    @Environment(\.palette) private var p
    let id: String
    let selected: Bool
    let action: () -> Void
    let content: Content
    @State private var hover = false
    init(id: String, selected: Bool, action: @escaping () -> Void, @ViewBuilder content: () -> Content) { self.id = id; self.selected = selected; self.action = action; self.content = content() }
    var body: some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.s) { content }
                .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s).frame(minHeight: CastleSpace.rowMinHeight)
                .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(selected ? p.rowSelected : hover ? p.rowHover : .clear))
                .overlay { if selected { RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).strokeBorder(p.rowSelectedOutline, lineWidth: 2) } }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).onHover { hover = $0 }
        .accessibilityAddTraits(selected ? .isSelected : []).accessibilityIdentifier(id)
    }
}

private struct PodsList: View {
    @Environment(\.palette) private var p
    let store: StoreOf<KubernetesFeature>
    var body: some View {
        CastleScroll {
            VStack(alignment: .leading, spacing: 0) {
                let active = store.activePods
                let finished = store.finishedPods
                if !active.isEmpty { RowsCard { ForEach(active) { pod in row(pod) } } }
                // Owner's last notes (T2): the pods that finished folded under their header at the end.
                if !finished.isEmpty {
                    if active.isEmpty { InactiveFoldNoneActive("No pod is running.", resource: "pods") }
                    InactiveFoldHeader("Finished", count: finished.count, open: store.inactiveShown, resource: "pods") { store.send(.inactiveFoldToggled) }
                    if store.inactiveShown { RowsCard { ForEach(finished) { pod in row(pod) } } }
                }
            }
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.l)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pods")
    }

    private func row(_ pod: Pod) -> some View {
        let status = KubernetesPresentation.status(of: pod)
        return RowButton(id: "kubernetes-row-\(pod.id)", selected: store.selectedPod == pod.id, action: { store.send(.selectPod(pod.id)) }) {
            VStack(alignment: .leading, spacing: 1) {
                Text(pod.name).font(.castle(.body, .medium)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                Text(store.namespace == nil ? pod.namespace : (pod.restarts > 0 ? "\(pod.restarts) restarts" : "No restarts"))
                    .font(.castle(.caption)).foregroundStyle(pod.restarts > 0 && store.namespace != nil ? p.orangeInk : p.text2).lineLimit(1)
            }.frame(maxWidth: .infinity, alignment: .leading)
            StatusView(status.shape, word: status.word, size: .row).lineLimit(1).frame(width: Column.status, alignment: .leading)
            Text(KubernetesPresentation.age(of: pod.created, now: store.now)).font(.castle(.caption)).foregroundStyle(p.text2)
                .frame(width: Column.age, alignment: .trailing)
        }
    }
}

private struct ServicesList: View {
    @Environment(\.palette) private var p
    let store: StoreOf<KubernetesFeature>
    var body: some View {
        CastleScroll {
            RowsCard {
                ForEach(store.visibleServices) { service in
                    RowButton(id: "kubernetes-row-\(service.id)", selected: store.selectedService == service.id, action: { store.send(.selectService(service.id)) }) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(service.name).font(.castle(.body, .medium)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                            Text((store.namespace == nil ? "\(service.namespace) · " : "") + "\(service.type) · \(KubernetesPresentation.ports(of: service))")
                                .font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail)
                        }.frame(maxWidth: .infinity, alignment: .leading)
                        // No active Open for a service no pod answers (no selector) or with only UDP ports; the help says why (T5).
                        let reason = KubernetesPresentation.cannotOpen(service)
                        Button("Open") { store.send(.openService(service.id, port: nil)) }
                            .buttonStyle(.castle(.secondary, size: .small)).disabled(KubernetesPresentation.openPort(of: service) == nil)
                            .help(reason ?? "Open \(service.name) in the browser")
                            .fixedSize().accessibilityIdentifier("kubernetes-open-\(service.id)")
                    }
                }
            }
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.l)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-services")
    }
}

// MARK: Detail panes

private struct PodDetail: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    let store: StoreOf<KubernetesFeature>
    let pod: Pod

    var body: some View {
        let status = KubernetesPresentation.status(of: pod)
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            // No head row: the tabs and Delete are in the toolbar row; the whole name is the first Info row.
            switch store.podTab {
            case .info:
                CastleScroll {
                    FormGroup {
                        FormRow("Name") { Text(pod.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).textSelection(.enabled) }
                        FormRow("Namespace") { Text(pod.namespace).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle).help(pod.namespace) }
                        FormRow("Status") { StatusView(status.shape, word: status.word, size: .row) }
                        FormRow("Ready") { Text("\(pod.ready)/\(pod.total)").foregroundStyle(p.text2) }
                        FormRow("Restarts") { Text("\(pod.restarts)").foregroundStyle(p.text2) }
                        FormRow("IP") { Text(pod.ip ?? "-").foregroundStyle(p.text2) }
                        FormRow("Node") { Text(pod.node ?? "-").foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle).help(pod.node ?? "") }
                        FormRow("Containers") { Text(pod.containers.joined(separator: ", ")).foregroundStyle(p.text2).lineLimit(2) }
                        FormRow("Age", divider: false) { Text(KubernetesPresentation.age(of: pod.created, now: store.now)).foregroundStyle(p.text2) }
                    }
                }
                .accessibilityIdentifier("kubernetes-pod-info")
            case .logs:
                logs
            case .terminal:
                PodTerminal(store: store, pod: pod)
            case .stats:
                PodStatsPane(stats: store.podStats)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        // An element of its own beside the tab (the head row used to be the other child): a container with one child hands its id to it.
        .overlay(alignment: .topLeading) { Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Details") }
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pod-detail")
    }

    private var logLines: some View {
        VStack(alignment: .leading, spacing: 2) {
            let lines = store.logs?.lines ?? []
            if pod.restarts > 0 {
                Toggle("Previous container", isOn: Binding(get: { store.previousLogs }, set: { store.send(.setPreviousLogs($0)) }))
                    .toggleStyle(.checkbox).font(.castle(.caption)).accessibilityIdentifier("kubernetes-logs-previous")
            }
            if let error = store.logs?.error {
                Text("Logs could not be read: \(error)").font(.castle(.caption)).foregroundStyle(p.orangeInk).accessibilityIdentifier("kubernetes-logs-error")
                Button("Try Again") { store.send(.retryLogs) }.buttonStyle(.castle(.secondary, size: .small)).accessibilityIdentifier("kubernetes-logs-retry")
            } else if lines.isEmpty {
                Text(store.logs?.ended == true ? "No log lines yet" : "Waiting for log lines…").font(.castle(.caption)).foregroundStyle(p.text2)
                    .accessibilityIdentifier("kubernetes-logs-empty")
            }
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line.text).font(.castle(.caption).monospaced()).foregroundStyle(line.stream == .stderr ? p.orangeInk : p.text)
                    .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
            }
        }
        .padding(CastleSpace.s)
    }

    @ViewBuilder private var logs: some View {
        Group {
            if isStatic { logLines.frame(maxHeight: .infinity, alignment: .top).clipped() }
            else { ScrollView { logLines }.defaultScrollAnchor(.bottom) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(p.fill))
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pod-logs")
    }
}

private struct ServiceDetail: View {
    @Environment(\.palette) private var p
    let store: StoreOf<KubernetesFeature>
    let service: KubeService

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            // No head row: the whole name is the first row.
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.m) {
                    FormGroup {
                        FormRow("Name") { Text(service.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).textSelection(.enabled) }
                        FormRow("Namespace") { Text(service.namespace).foregroundStyle(p.text2) }
                        FormRow("Type") { Badge(service.type) }
                        FormRow("Cluster IP") { Text(KubernetesPresentation.clusterIP(of: service)).foregroundStyle(p.text2) }
                        FormRow("External IP") { Text(service.externalIP ?? "-").foregroundStyle(p.text2) }
                        FormRow("Selector", divider: false) {
                            Text(service.selector.isEmpty ? "-" : service.selector.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ", "))
                                .foregroundStyle(p.text2).lineLimit(2)
                        }
                    }
                    // Why it has no Open, in one line (T5); or the last Open's failure in plain words with kubectl's text under Details.
                    if let reason = KubernetesPresentation.cannotOpen(service) {
                        Text(reason).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("kubernetes-service-cannot-open")
                    } else if let failure = store.openFailure, failure.serviceID == service.id {
                        VStack(alignment: .leading, spacing: CastleSpace.xs) {
                            Text(failure.words).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                                .accessibilityIdentifier("kubernetes-open-failure")
                            DisclosureGroup("Details") {
                                Text(failure.details).font(.castle(.caption)).foregroundStyle(p.text2).textSelection(.enabled)
                                    .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                                    .accessibilityIdentifier("kubernetes-open-failure-details")
                            }
                            .font(.castle(.caption)).accessibilityIdentifier("kubernetes-open-failure-disclosure")
                        }
                    }
                    let forwards = store.forwards.filter { $0.namespace == service.namespace && $0.service == service.name }
                    if !forwards.isEmpty {
                        FormGroup("Forwarding") {
                            ForEach(Array(forwards.enumerated()), id: \.element.id) { index, forward in
                                FormRow("localhost:\(forward.localPort)", detail: "to port \(forward.remotePort)", divider: index < forwards.count - 1) {
                                    Button("Stop") { store.send(.stopForward(forward.id)) }
                                        .buttonStyle(.castle(.secondary, size: .small)).accessibilityIdentifier("kubernetes-stop-forward-\(forward.service)-\(forward.remotePort)")
                                }
                            }
                        }
                        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-forwards")
                    }
                    FormGroup("Ports") {
                        ForEach(Array(service.ports.enumerated()), id: \.offset) { index, port in
                            FormRow(port.name.map { "\($0) \(port.port)" } ?? "Port \(port.port)", detail: "to \(port.targetPort)", divider: index < service.ports.count - 1) {
                                HStack(spacing: CastleSpace.s) {
                                    if port.proto != "TCP" { Text(port.proto).foregroundStyle(p.text2) }
                                    let reason = KubernetesPresentation.cannotOpen(service, port: port)
                                    Button("Open") { store.send(.openService(service.id, port: port.port)) }
                                        .buttonStyle(.castle(.secondary, size: .small)).disabled(reason != nil).help(reason ?? "Open port \(port.port) in the browser")
                                        .accessibilityIdentifier("kubernetes-open-\(service.id)-\(port.port)\(port.proto == "TCP" ? "" : "-\(port.proto.lowercased())")")
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(CastleSpace.m).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { CardBackground() }.clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        // An element of its own beside the tab (the head row used to be the other child): a container with one child hands its id to it.
        .overlay(alignment: .topLeading) { Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Details") }
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-service-detail")
    }
}

// MARK: Terminal, Stats, Turn On

/// The pod's Terminal tab: a shell in its first container (`kubectl exec -it`), owned by the pane like the containers' Terminal tab.
private struct PodTerminal: View {
    @Environment(\.isStaticRender) private var isStatic
    let store: StoreOf<KubernetesFeature>
    let pod: Pod

    static let pictureLines = ["/ # hostname", "web-6d8f7c9b4-x2k9p", "/ # ls /usr/share/nginx/html", "50x.html    index.html", "/ # "]

    var body: some View {
        Group {
            if pod.phase != "Running" {
                VStack(spacing: CastleSpace.m) {
                    QuietNote("\(pod.name) is not running, so it has no shell. Its terminal opens once it runs.")
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier("kubernetes-terminal-not-running")
            } else if isStatic {
                TerminalPaneView(model: Self.pictureModel(pod.name), staticLines: Self.pictureLines)
            } else if let opener = store.terminalOpener {
                OwnedTerminalPane(title: pod.name) { size in try await opener.open(size) }.id(pod.id)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .clipShape(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pod-terminal")
    }

    @MainActor static func pictureModel(_ title: String) -> TerminalModel {
        let model = TerminalModel(title: title) { _ in throw DeskError.notBuiltYet }
        model.showForPicture(.connected)
        return model
    }
}

/// The pod's Stats tab: CPU and memory from metrics-server, or one calm line saying why there are none.
private struct PodStatsPane: View {
    @Environment(\.palette) private var p
    let stats: KubernetesFeature.PodStats?

    var body: some View {
        Group {
            switch stats {
            case let .usage(cpu, memory)?:
                CastleScroll {
                    FormGroup {
                        FormRow("CPU", detail: "\(cpu)m of one CPU") { Text(KubernetesPresentation.cpu(millicores: cpu)).monospacedDigit().foregroundStyle(p.text2) }
                        FormRow("Memory", divider: false) { Text(MemoryText.figure(memory)).monospacedDigit().foregroundStyle(p.text2) }
                    }
                    Text("From metrics-server, every few seconds.").font(.castle(.caption)).foregroundStyle(p.text3).padding(.top, CastleSpace.s)
                }
                .accessibilityIdentifier("kubernetes-stats-figures")
            case .noMetricsServer?:
                note("Stats need metrics-server, which this cluster doesn't run.", id: "kubernetes-stats-no-metrics")
            case .notYet?:
                note("No figures for this pod yet. metrics-server reads running pods every 15 seconds or so.", id: "kubernetes-stats-not-yet")
            case let .failed(message)?:
                note("Stats could not be read: \(Sentences.ended(message))", id: "kubernetes-stats-error")
            case .loading?, nil:
                Text(ProgressWord.loading("stats")).font(.castle(.body)).foregroundStyle(p.text2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier("kubernetes-stats-loading")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pod-stats")
    }

    private func note(_ text: String, id: String) -> some View {
        Text(text).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            .padding(CastleSpace.l).frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityIdentifier(id)
    }
}

/// Kubernetes is off for the machine: says plainly that it runs inside the machine and is turned on per machine; Turn On works in place.
private struct KubernetesOffView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<KubernetesFeature>

    var body: some View {
        let machine = store.machine ?? "this machine"
        // DS-REQUEST: EmptyListView's button carries no accessibility id; same look here, with the id.
        VStack(spacing: CastleSpace.m) {
            Image(systemName: "helm").font(.system(size: 40, weight: .light)).foregroundStyle(p.text3).accessibilityHidden(true)
            Text(KubernetesWords.offTitle(machine)).font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                .accessibilityIdentifier("kubernetes-off-title")
            Text(KubernetesWords.offLine(machine))
                .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 440).accessibilityIdentifier("kubernetes-off-line")
            if case let .failed(_, message) = store.turnOn {
                Text("Couldn't turn on Kubernetes: \(Sentences.ended(message))").font(.castle(.body)).foregroundStyle(p.redInk)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 440)
                    .accessibilityIdentifier("kubernetes-turn-on-error")
            }
            Button(store.turnOn.map { if case .failed = $0 { true } else { false } } == true ? "Try Again" : "Turn On Kubernetes") { store.send(.turnOnTapped) }
                .buttonStyle(.castle(.primary, size: .big)).fixedSize().padding(.top, CastleSpace.xs).accessibilityIdentifier("kubernetes-turn-on")
            Button("Machine Settings…") { store.send(.enableTapped) }
                .buttonStyle(.castle(.plain)).fixedSize().accessibilityIdentifier("kubernetes-enable")
        }
        .padding(CastleSpace.pageMargin).frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-off")
    }
}

/// Turn On runs: the machine restarts with Kubernetes on; its steps (or one line) and the time so far, in place of the off state.
private struct TurnOnProgress: View {
    @Environment(\.palette) private var p
    let machine: String
    var turningOff = false
    let progress: OperationProgress?

    var body: some View {
        VStack(spacing: CastleSpace.m) {
            Image(systemName: "helm").font(.system(size: 40, weight: .light)).foregroundStyle(p.text3).accessibilityHidden(true)
            Text(turningOff ? KubernetesWords.turningOff(machine) : KubernetesWords.turningOn(machine)).font(.castle(.title, .semibold)).foregroundStyle(p.text)
                .accessibilityAddTraits(.isHeader).accessibilityIdentifier("kubernetes-turn-on-title")
            if let progress, !progress.steps.isEmpty {
                // The real steps (restart, download Kubernetes with its amount, start it), never the Linux image (T3).
                StepProgressView(rows: progress.steps.map { step in
                    StepRow(title: progress.words(step), status: StepRow.Status(rawValue: step.status.rawValue) ?? .waiting)
                }, line: progress.lastLine, fraction: progress.current?.step == .kubernetesDownload ? progress.fraction : nil, total: progress.footer,
                   idPrefix: "kubernetes-turn-on")
                .frame(maxWidth: 440)
            } else {
                StepProgressLine(text: progress?.stepLine ?? "Restarting the machine…", elapsed: nil, id: "kubernetes-turn-on-line")
            }
            Text("\(machine)'s containers come back when it is running again." + (turningOff ? "" : " " + KubernetesNotice.whoDownloads))
                .font(.castle(.caption)).foregroundStyle(p.text3).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 440).accessibilityIdentifier("kubernetes-turn-on-note")
        }
        .padding(CastleSpace.pageMargin).frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-turn-on-progress")
    }
}

/// The words of Kubernetes being off and being turned on (synthesis §5: Kubernetes runs inside the machine and is turned on per machine).
enum KubernetesWords {
    static func offTitle(_ machine: String) -> String { "Kubernetes is off for \(machine)" }
    static func offLine(_ machine: String) -> String {
        "Kubernetes runs inside a Colima machine and is turned on for each machine. Turn it on and \(machine) restarts with a small cluster."
    }
    static func turningOn(_ machine: String) -> String { "Turning on Kubernetes for \(machine)…" }
    static func turningOff(_ machine: String) -> String { "Turning off Kubernetes for \(machine)…" }
}
