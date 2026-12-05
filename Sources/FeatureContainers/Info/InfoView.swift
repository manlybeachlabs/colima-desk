import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Info tab: container details or group members, each copyable value with a copy button.
public struct InfoView: View {
    let store: StoreOf<InfoFeature>
    /// The container as the list knows it (shown while inspect loads); nil for a group.
    let container: Container?

    public init(store: StoreOf<InfoFeature>, container: Container? = nil) {
        self.store = store
        self.container = container
    }

    public var body: some View {
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.gapBetweenGroups) {
                switch store.target {
                case .group(let project):
                    GroupInfo(project: project, send: { store.send($0) })
                case .container:
                    if let error = store.error {
                        NoticeBox(tint: .red) {
                            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                                Text(error.message).font(.castle(.body))
                                Button("Try Again") { store.send(.reload) }.buttonStyle(.castle(.secondary, size: .small)).accessibilityIdentifier("containers-info-retry")
                            }
                        }
                        .accessibilityIdentifier("containers-info-error")
                    }
                    if let details = store.details {
                        ContainerInfo(details: details, send: { store.send($0) })
                    } else if let container {
                        ContainerInfo(details: ContainerDetails(container: container), loading: store.isLoading, send: { store.send($0) })
                    } else if store.isLoading {
                        IndeterminateMeter().accessibilityIdentifier("containers-info-loading")
                    }
                }
            }
            .padding(CastleSpace.l)
        }
        .accessibilityIdentifier("containers-info")
        .onAppear { store.send(.onAppear) }
    }
}

/// One row of Info: a label, the value (selectable, cut in the middle), a copy button when it can be copied.
struct InfoRow: View {
    @Environment(\.palette) private var p
    let label: String
    let value: String
    let field: String
    var copy: Bool = true
    var divider: Bool = true
    let send: (InfoFeature.Action) -> Void

    var body: some View {
        FormRow(label, divider: divider, labelWidth: 110) {
            HStack(spacing: CastleSpace.s) {
                Text(value).font(.castle(.body)).foregroundStyle(p.text).lineLimit(2).truncationMode(.middle).multilineTextAlignment(.trailing)
                    .textSelection(.enabled)
                    .accessibilityLabel("\(label): \(value)")
                    .accessibilityIdentifier("containers-info-\(field)")
                if copy {
                    CopyButton("Copy \(label)", symbol: "doc.on.doc", iconOnly: true, id: "containers-info-\(field)-copy", kind: .plain, size: .icon) {
                        send(.copy(value))
                        return true
                    }
                }
            }
        }
    }
}

struct ContainerInfo: View {
    let details: ContainerDetails
    var loading = false
    let send: (InfoFeature.Action) -> Void

    var body: some View {
        let c = details.container
        FormGroup("Container") {
            InfoRow(label: "Name", value: c.name, field: "name", send: send)
            InfoRow(label: "ID", value: c.shortID, field: "id", send: send)
            InfoRow(label: "Image", value: c.image, field: "image", send: send)
            InfoRow(label: "Status", value: c.status.prefix(1).uppercased() + c.status.dropFirst(), field: "status", copy: false, send: send)
            InfoRow(label: "Health", value: c.health == .none ? "No health check" : c.health.rawValue.capitalized, field: "health", copy: false, send: send)
            InfoRow(label: "Restarts", value: "\(c.restarts)", field: "restarts", copy: false, send: send)
            InfoRow(label: "Created", value: c.created.formatted(date: .abbreviated, time: .shortened), field: "created", copy: false,
                    divider: !details.command.isEmpty || loading, send: send)
            if !details.command.isEmpty {
                InfoRow(label: "Command", value: (details.entrypoint + details.command).joined(separator: " "), field: "command", divider: false, send: send)
            }
        }
        FormGroup("Ports") {
            if c.ports.isEmpty { InfoRow(label: "Ports", value: "None published", field: "ports", copy: false, divider: false, send: send) }
            ForEach(Array(c.ports.enumerated()), id: \.offset) { index, port in
                let text = ContainersListModel.portText(port)
                InfoRow(label: port.hostIP.map { $0 == "0.0.0.0" ? "All addresses" : $0 } ?? "Port", value: text, field: "port-\(index)",
                        divider: index < c.ports.count - 1, send: send)
            }
        }
        if !c.mounts.isEmpty {
            FormGroup("Mounts") {
                // Source above Destination, each on its own row so a long path truncates in the middle, not under its label.
                ForEach(Array(c.mounts.enumerated()), id: \.offset) { index, mount in
                    InfoRow(label: "Source", value: mount.source, field: "mount-\(index)-source", send: send)
                    InfoRow(label: "Destination", value: "\(mount.destination)\(mount.readOnly ? " (read only)" : "")", field: "mount-\(index)",
                            divider: index < c.mounts.count - 1, send: send)
                }
            }
        }
        FormGroup("Networks") {
            if c.networks.isEmpty { InfoRow(label: "Networks", value: "None", field: "networks", copy: false, divider: false, send: send) }
            ForEach(Array(c.networks.enumerated()), id: \.offset) { index, network in
                InfoRow(label: index == 0 ? (details.ipAddress ?? "Network") : "Network", value: network, field: "network-\(index)",
                        divider: index < c.networks.count - 1, send: send)
            }
        }
        if !c.labels.isEmpty {
            FormGroup("Labels") {
                let keys = c.labels.keys.sorted()
                ForEach(Array(keys.enumerated()), id: \.offset) { index, key in
                    InfoRow(label: key, value: c.labels[key] ?? "", field: "label-\(index)", divider: index < keys.count - 1, send: send)
                }
            }
        }
    }
}

struct GroupInfo: View {
    @Environment(\.palette) private var p
    let project: ComposeProject
    let send: (InfoFeature.Action) -> Void

    var body: some View {
        FormGroup("Project") {
            InfoRow(label: "Name", value: project.name, field: "name", send: send)
            InfoRow(label: "Running", value: ContainersListModel.groupSubtitle(project), field: "running", copy: false, divider: project.workingDir != nil, send: send)
            if let dir = project.workingDir {
                FormRow("Folder", divider: false, labelWidth: 110) {
                    HStack(spacing: CastleSpace.s) {
                        Text(dir).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                            .accessibilityIdentifier("containers-info-folder")
                        Button("Show in Finder") { send(.showInFinder) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                            .accessibilityIdentifier("containers-info-show-in-finder")
                    }
                }
            }
        }
        FormGroup("Containers") {
            ForEach(Array(project.containers.enumerated()), id: \.element.id) { index, member in
                Button { send(.memberTapped(member.id)) } label: {
                    FormRow(member.composeService ?? member.name, divider: index < project.containers.count - 1, labelWidth: 160) {
                        HStack(spacing: CastleSpace.s) {
                            Text(member.image).font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
                            StatusDot(ContainersListModel.tone(member))
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(member.name), \(ContainersListModel.stateWord(member))")
                .accessibilityIdentifier("containers-info-member-\(ContainersListModel.slug(member.name))")
            }
        }
    }
}
