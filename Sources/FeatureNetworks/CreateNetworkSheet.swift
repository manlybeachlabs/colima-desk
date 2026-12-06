import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The "New Network" sheet: a message, Name; under Advanced: IPv6, Subnet (IPv4) and Driver (r5 §5.3, synthesis §5 words).
struct CreateNetworkSheet: View {
    static let message = "Containers on the same network reach each other by name. Compose makes one for each project, so you rarely need to make one yourself."
    static let subnetHelp = "Leave empty to let Docker choose."
    static let driverHelp = "macvlan and ipvlan attach to the machine's network, not your Mac's."
    static let helpURL = URL(string: "https://docs.docker.com/engine/network/")!

    let store: StoreOf<CreateNetworkFeature>
    @Environment(\.palette) private var p
    @Environment(\.openURL) private var openURL

    var body: some View {
        SheetSurface(title: "New Network", width: 470) {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                Text(Self.message).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("networks-create-message")
                FormGroup {
                    FormControlRow("Name", divider: false) {
                        CastleField("my-network", label: "Name", text: Binding(get: { store.name }, set: { store.send(.nameChanged($0)) }), width: 220)
                            .accessibilityIdentifier("networks-create-name-field")
                    }
                    .accessibilityElement(children: .contain).accessibilityIdentifier("networks-create-name")
                }
                if let problem = store.problem { ValidationMessage(problem).accessibilityIdentifier("networks-create-name-problem") }
                Button { store.send(.advancedToggled) } label: {
                    HStack(spacing: CastleSpace.xs) {
                        Image(systemName: "chevron.right").font(.castle(.caption, .semibold)).rotationEffect(.degrees(store.showsAdvanced ? 90 : 0))
                        Text("Advanced").font(.castle(.body, .semibold))
                    }
                    .foregroundStyle(p.text)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain).accessibilityIdentifier("networks-create-advanced").accessibilityValue(store.showsAdvanced ? "open" : "closed")
                if store.showsAdvanced {
                    FormGroup {
                        ToggleRow("IPv6", isOn: Binding(get: { store.ipv6 }, set: { store.send(.ipv6Changed($0)) }), divider: false, id: "networks-create-ipv6")
                        FormControlRow("Subnet (IPv4)", help: store.subnetProblem == nil ? Self.subnetHelp : nil) {
                            CastleField("172.30.30.0/24", label: "Subnet (IPv4)", text: Binding(get: { store.subnet }, set: { store.send(.subnetChanged($0)) }), width: 180)
                                .overlay { if store.subnetProblem != nil { Capsule().strokeBorder(p.orange, lineWidth: 1) } }
                                .accessibilityIdentifier("networks-create-subnet")
                        }
                        FormControlRow("Driver", help: Self.driverHelp) {
                            DriverPopUp(options: CreateNetworkFeature.State.drivers, selection: store.driverIndex) { store.send(.driverSelected($0)) }
                        }
                    }
                    if let problem = store.subnetProblem { ValidationMessage(problem).accessibilityIdentifier("networks-create-subnet-problem") }
                }
                if let failure = store.failure {
                    NoticeBox(tint: .orange) {
                        Text([failure.message, failure.recovery].compactMap { $0 }.joined(separator: ". ")).font(.castle(.body)).foregroundStyle(p.text).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .accessibilityIdentifier("networks-create-failure")
                }
            }
        } footer: {
            Button { openURL(Self.helpURL) } label: { Image(systemName: "questionmark.circle") }
                .buttonStyle(.plain).foregroundStyle(p.text2).accessibilityLabel("Help").accessibilityIdentifier("networks-create-help")
            Spacer()
            Button("Cancel") { store.send(.cancel) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("networks-create-cancel")
            Button("Create") { store.send(.submit) }.buttonStyle(.castle(.primary)).disabled(!store.canSubmit).keyboardShortcut(.defaultAction).accessibilityIdentifier("networks-create-submit")
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("networks-create")
    }
}

/// The New Network sheet's own surfaces (area A5): Advanced open, filled, and a bad subnet. The Networks page list adds them to its own.
public enum CreateNetworkSurfaces {
    @MainActor public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "networks.create-sheet-advanced", width: 480, height: 560) {
            sheet(.init(machine: "default", name: "lab", showsAdvanced: true, ipv6: true, subnet: "172.30.30.0/24"))
        },
        SnapshotSurface(id: "networks.create-sheet-bad-subnet", width: 480, height: 580) {
            sheet(.init(machine: "default", name: "lab", showsAdvanced: true, subnet: "172.30.30/24"))
        },
    ]

    @MainActor static func sheet(_ state: CreateNetworkFeature.State) -> AnyView {
        let store = Store(initialState: state) { CreateNetworkFeature() }
        return AnyView(PaletteRoot { CreateNetworkSheet(store: store) }.environment(\.isStaticRender, true))
    }
}

/// The driver pop-up: a menu in the app, its label alone in an offscreen render (menus are AppKit views the renderer cannot draw).
struct DriverPopUp: View {
    let options: [String]
    let selection: Int
    let choose: (Int) -> Void
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        let title = options[min(max(selection, 0), options.count - 1)]
        let face = HStack(spacing: CastleSpace.xs) {
            Text(title).font(.castle(.body)).foregroundStyle(p.text)
            Image(systemName: "chevron.up.chevron.down").font(.castle(.caption)).foregroundStyle(p.text2)
        }
        if isStatic {
            face.fixedSize().accessibilityLabel("Driver").accessibilityValue(title).accessibilityIdentifier("networks-create-driver")
        } else {
            Menu {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Button { choose(index) } label: {
                        if index == selection { Label(option, systemImage: "checkmark") } else { Text(option) }
                    }
                }
            } label: { face }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Driver").accessibilityValue(title).accessibilityIdentifier("networks-create-driver")
        }
    }
}
