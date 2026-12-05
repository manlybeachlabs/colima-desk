import CastleDesign
import ComposableArchitecture
import SwiftUI

/// The "New Network" sheet.
struct CreateNetworkSheet: View {
    let store: StoreOf<CreateNetworkFeature>
    @Environment(\.palette) private var p

    var body: some View {
        SheetSurface(title: "New Network", width: 440) {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                LabelledField("Name", text: Binding(get: { store.name }, set: { store.send(.nameChanged($0)) }), placeholder: "my-network",
                              help: "Containers on this network reach each other by name", problem: store.problem, id: "networks-create-name")
                FormGroup {
                    ChoiceRow("Driver", options: CreateNetworkFeature.State.drivers, selection: Binding(get: { store.driverIndex }, set: { store.send(.driverSelected($0)) }),
                              divider: false, id: "networks-create-driver")
                }
                if let failure = store.failure {
                    NoticeBox(tint: .orange) {
                        Text([failure.message, failure.recovery].compactMap { $0 }.joined(separator: ". ")).font(.castle(.body)).foregroundStyle(p.text).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .accessibilityIdentifier("networks-create-failure")
                }
            }
        } footer: {
            Spacer()
            Button("Cancel") { store.send(.cancel) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("networks-create-cancel")
            Button("Create") { store.send(.submit) }.buttonStyle(.castle(.primary)).disabled(!store.canSubmit).keyboardShortcut(.defaultAction).accessibilityIdentifier("networks-create-submit")
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("networks-create")
    }
}
