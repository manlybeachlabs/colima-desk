import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Import Image sheet: the file, its progress, then what Docker loaded (or why it could not).
public struct ImportSheetView: View {
    let store: StoreOf<ImportFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<ImportFeature>) { self.store = store }

    public var body: some View {
        SheetSurface(title: "Import Image", message: Self.message(machine: store.machine), content: {
            VStack(alignment: .leading, spacing: CastleSpace.s) {
                FormCard {
                    SheetFormRow("File", divider: false) {
                        Text(store.file.lastPathComponent).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                            .help(store.file.path).accessibilityIdentifier("images-import-file")
                    }
                }
                switch store.phase {
                case let .sending(progress):
                    VStack(alignment: .leading, spacing: CastleSpace.xs) {
                        Meter(progress.fraction).accessibilityIdentifier("images-import-meter")
                        Text(store.progressLine).font(.castle(.caption)).foregroundStyle(p.text2).monospacedDigit()
                            .accessibilityIdentifier("images-import-progress")
                    }
                case .done:
                    Label(store.doneLine, systemImage: "checkmark.circle.fill").font(.castle(.body)).foregroundStyle(p.text)
                        .accessibilityElement(children: .combine).accessibilityIdentifier("images-import-done")
                case let .failed(message):
                    ValidationMessage(message).accessibilityIdentifier("images-import-error")
                }
            }
        }, footer: {
            Spacer()
            switch store.phase {
            case .sending:
                Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("images-import-cancel")
            case .done:
                Button("Close") { store.send(.closeTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("images-import-close")
            case .failed:
                Button("Close") { store.send(.closeTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("images-import-close")
                Button("Choose Another File…") { store.send(.chooseAnotherTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("images-import-again")
            }
        })
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("images-import-sheet")
    }

    /// The line under the title.
    static func message(machine: String) -> String {
        "Loads the images of an archive made by docker save into the machine \(machine)."
    }
}
