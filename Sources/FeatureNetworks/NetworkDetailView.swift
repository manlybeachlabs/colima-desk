import CastleDesign
import DeskKit
import SwiftUI

/// The inspect panel of one network. Sends page actions through `send`.
struct NetworkDetailView: View {
    @Environment(\.palette) private var p
    let network: Network
    let isWorking: Bool
    let send: (NetworksFeature.Action) -> Void

    var body: some View {
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                // No title row (the toolbar row has the page's title; Esc or a click on the list's empty space clears the selection):
                // the whole name is the first row, with its badges.
                FormGroup("Details") {
                    FormRow("Name", labelWidth: 80) {
                        HStack(spacing: CastleSpace.s) {
                            Text(network.name).font(.castle(.body, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                                .accessibilityIdentifier("networks-info-name")
                            if network.isBuiltIn { Badge("Built-in") }
                            if network.internal { Badge("Internal", tone: .orange) }
                        }
                    }
                    row("ID", network.id, mono: true)
                    row("Driver", network.driver)
                    row("Scope", network.scope)
                    row("Subnet", network.subnet ?? "None")
                    row("Gateway", network.gateway ?? "None")
                    row("Internal", network.internal ? "Yes" : "No")
                    row("Created", network.created.formatted(date: .abbreviated, time: .omitted), divider: network.labels.isEmpty ? false : true)
                    if !network.labels.isEmpty {
                        row("Labels", network.labels.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: "\n"), divider: false)
                    }
                }
                FormGroup("Containers") {
                    if network.containers.isEmpty {
                        FormRow("No containers attached", divider: false) { EmptyView() }.accessibilityIdentifier("networks-no-containers")
                    }
                    ForEach(Array(network.containers.enumerated()), id: \.offset) { index, name in
                        Button { send(.openContainerTapped(name)) } label: {
                            FormRow(name, divider: index < network.containers.count - 1) {
                                Image(systemName: "chevron.right").font(.castle(.caption)).foregroundStyle(p.text3)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Show container \(name)")
                        .accessibilityIdentifier("networks-container-\(name)")
                    }
                }
                HStack(spacing: CastleSpace.s) {
                    CopyButton("Copy ID", symbol: "doc.on.doc", id: "networks-copy-id") { send(.copyIDTapped); return true }
                    Button("Delete") { send(.deleteTapped(network.id)) }.buttonStyle(.castle(.destructive)).disabled(network.isBuiltIn || isWorking)
                        .accessibilityIdentifier("networks-delete")
                }
                if network.isBuiltIn {
                    QuietNote("Built-in networks come with Docker and cannot be deleted.").accessibilityIdentifier("networks-builtin-note")
                }
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("networks-detail")
    }

    private func row(_ label: String, _ value: String, mono: Bool = false, divider: Bool = true) -> some View {
        FormRow(label, divider: divider, labelWidth: 80) {
            Text(value).font(mono ? .system(size: CastleScale.caption, design: .monospaced) : .castle(.body)).foregroundStyle(p.text2)
                .lineLimit(mono ? 1 : nil).truncationMode(.middle).multilineTextAlignment(.trailing).textSelection(.enabled)
        }
    }
}
