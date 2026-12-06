import CastleDesign
import ComposableArchitecture
import DeskKit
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
            .toast(store.toast)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("page-kubernetes")
            .onAppear { store.send(.onAppear) }
            .onDisappear { store.send(.onDisappear) }
            .onChange(of: store.engine) { store.send(.engineChanged) }
    }

    static func name(of id: String) -> String { id.split(separator: "/", maxSplits: 1).last.map(String.init) ?? id }

    /// The page title is the sidebar row that opened it ("Pods" or "Services"), like the other list pages.
    private var title: String { store.section == .pods ? "Pods" : "Services" }
    static let listWidth: CGFloat = 352

    /// What the engine-off line names: "pods" or "services".
    private var noun: String { store.section == .pods ? "pods" : "services" }

    @ViewBuilder private var content: some View {
        if EngineUnavailable.showsEngineOff(store.engine, hasAnswer: store.hasAnswer) {
            // The one engine-off state (T12), centred in the page; nothing while the shell does not know yet.
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title)
                EngineOffPage(engine: store.engine, noun: noun, idPrefix: store.section.rawValue) { store.send(.engineOff($0)) }
            }
        } else {
            loadContent
        }
    }

    @ViewBuilder private var loadContent: some View {
        switch store.load {
        case .idle:
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.machine)
                Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityHidden(true)
            }
        case .loading:
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.machine)
                DelayedLoading(noun: noun, id: "kubernetes-loading")
            }
        case .off:
            // Centred in the page (never in the list column), like the engine-off state.
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.machine)
                // DS-REQUEST: EmptyListView's button carries no accessibility id; same look here, with the id.
                VStack(spacing: CastleSpace.m) {
                    Image(systemName: "helm").font(.system(size: 40, weight: .light)).foregroundStyle(p.text3).accessibilityHidden(true)
                    Text("Kubernetes is off for this machine").font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                    Text("Turn it on in the machine's settings and the machine restarts with a small cluster.")
                        .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    Button("Enable Kubernetes") { store.send(.enableTapped) }
                        .buttonStyle(.castle(.primary, size: .big)).fixedSize().padding(.top, CastleSpace.xs).accessibilityIdentifier("kubernetes-enable")
                }
                .padding(CastleSpace.pageMargin).frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-off")
            }
        case let .failed(error) where error.code == .machineNotRunning:
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.machine)
                EmptyListView(title: store.machineStopping ? "Stopping…" : "Machine is stopped",
                              sentence: store.machineStopping ? "\(store.machine ?? "The machine") is shutting down. Its pods and services show again when it is started."
                                                              : "Start \(store.machine ?? "the machine") to see its pods and services.", button: "Open Machines") {
                    store.send(.openMachinesTapped)
                }
                .accessibilityIdentifier(store.machineStopping ? "kubernetes-machine-stopping" : "kubernetes-machine-stopped")
            }
        case let .failed(error):
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.machine)
                ErrorScreen(title: "Kubernetes could not be read", sentence: error.message, details: error.recovery, id: "kubernetes-error") { store.send(.reload) }
            }
        case .loaded:
            loaded
        }
    }

    private var loaded: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: store.subtitle)
                toolbar.padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.s)
                list
            }
            .frame(width: Self.listWidth)
            Rectangle().fill(p.sep).frame(width: 0.5)
            detail.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    @ViewBuilder private var detail: some View {
        if let pod = store.podDetail, store.section == .pods {
            PodDetail(store: store, pod: pod).padding(CastleSpace.l)
        } else if let service = store.serviceDetail, store.section == .services {
            ServiceDetail(store: store, service: service).padding(CastleSpace.l)
        } else {
            Text("No Selection").font(.castle(.body)).foregroundStyle(p.text2).frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("kubernetes-no-selection")
        }
    }

    private var toolbar: some View {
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
            Button { store.send(.reload) } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(.castle(.secondary, size: .icon)).help("Refresh").accessibilityLabel("Refresh").accessibilityIdentifier("kubernetes-refresh")
        }
    }

    @ViewBuilder private var list: some View {
        switch store.section {
        case .pods:
            if store.visiblePods.isEmpty { EmptyListView(title: "No pods here", sentence: "This namespace has no pods.").accessibilityIdentifier("kubernetes-empty") }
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
            RowsCard {
                ForEach(store.visiblePods) { pod in
                    let status = KubernetesPresentation.status(of: pod)
                    RowButton(id: "kubernetes-row-\(pod.id)", selected: store.selectedPod == pod.id, action: { store.send(.selectPod(pod.id)) }) {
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
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.l)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-pods")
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
                        Button("Open") { store.send(.openService(service.id, port: nil)) }
                            .buttonStyle(.castle(.secondary, size: .small)).disabled(KubernetesPresentation.openPort(of: service) == nil)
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
            HStack {
                Text(pod.name).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(2).truncationMode(.middle)
                Spacer(minLength: CastleSpace.s)
                Button { store.send(.selectPod(nil)) } label: { Image(systemName: "xmark") }
                    .buttonStyle(.castle(.plain, size: .icon)).accessibilityLabel("Close").accessibilityIdentifier("kubernetes-close")
            }
            HStack {
                KubeTabs(items: [("Info", "kubernetes-info"), ("Logs", "kubernetes-logs")], selection: store.podTab == .info ? 0 : 1) {
                    store.send(.setPodTab($0 == 0 ? .info : .logs))
                }
                Button("Delete") { store.send(.deleteTapped) }.buttonStyle(.castle(.destructive, size: .small)).accessibilityIdentifier("kubernetes-delete")
            }
            switch store.podTab {
            case .info:
                CastleScroll {
                    FormGroup {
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
            }
        }
        .padding(CastleSpace.m).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { CardBackground() }.clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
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
            HStack {
                Text(service.name).font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(2).truncationMode(.middle)
                Spacer(minLength: CastleSpace.s)
                Button { store.send(.selectService(nil)) } label: { Image(systemName: "xmark") }
                    .buttonStyle(.castle(.plain, size: .icon)).accessibilityLabel("Close").accessibilityIdentifier("kubernetes-close")
            }
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.m) {
                    FormGroup {
                        FormRow("Namespace") { Text(service.namespace).foregroundStyle(p.text2) }
                        FormRow("Type") { Badge(service.type) }
                        FormRow("Cluster IP") { Text(KubernetesPresentation.clusterIP(of: service)).foregroundStyle(p.text2) }
                        FormRow("External IP") { Text(service.externalIP ?? "-").foregroundStyle(p.text2) }
                        FormRow("Selector", divider: false) {
                            Text(service.selector.isEmpty ? "-" : service.selector.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: ", "))
                                .foregroundStyle(p.text2).lineLimit(2)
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
                                    Button("Open") { store.send(.openService(service.id, port: port.port)) }
                                        .buttonStyle(.castle(.secondary, size: .small)).disabled(port.proto != "TCP")
                                        .accessibilityIdentifier("kubernetes-open-\(service.id)-\(port.port)")
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(CastleSpace.m).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { CardBackground() }.clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityIdentifier("kubernetes-service-detail")
    }
}
