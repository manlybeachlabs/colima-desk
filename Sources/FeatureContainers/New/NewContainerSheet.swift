import CastleDesign
import ComposableArchitecture
import SwiftUI

/// The New Container sheet. Skeleton: the frame and Cancel; A5 fills the form (OrbStack's fields).
public struct NewContainerSheet: View {
    @Environment(\.palette) private var p
    let store: StoreOf<NewContainerFeature>

    public init(store: StoreOf<NewContainerFeature>) { self.store = store }

    public var body: some View {
        SheetSurface(title: "New Container", message: "Runs on the Colima machine \(store.machine).") {
            FormCard {
                SheetFormRow("Image", divider: false) {
                    Text(store.image.isEmpty ? "nginx:latest" : store.image).font(.castle(.body))
                        .foregroundStyle(store.image.isEmpty ? p.text3 : p.text).accessibilityIdentifier("containers-new-image")
                }
            }
        } footer: {
            Spacer()
            Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("containers-new-cancel")
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("containers-new-sheet")
    }
}

extension View {
    /// Presents New Container from the Containers page's store (one line in `ContainersView`).
    public func newContainerSheet(_ store: Binding<StoreOf<NewContainerFeature>?>) -> some View {
        sheet(item: store) { NewContainerSheet(store: $0) }
    }
}
