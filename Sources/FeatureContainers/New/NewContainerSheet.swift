import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The New Container sheet, 470 wide (r5 §5.2): fields scroll, the footer stays. Ids start with `containers-new-`.
public struct NewContainerSheet: View {
    @Bindable var store: StoreOf<NewContainerFeature>
    @Environment(\.palette) private var p
    @Environment(\.openURL) private var openURL

    public init(store: StoreOf<NewContainerFeature>) { self.store = store }

    static let fieldWidth: CGFloat = 220

    public var body: some View {
        SheetSurface(title: NewContainerText.title, width: 470) {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                Text(NewContainerText.message(machine: store.machine)).font(.castle(.body)).foregroundStyle(p.text2)
                    .accessibilityIdentifier("containers-new-message")
                Group {
                    // The offscreen renderer cannot draw a scroll view: it gets the fields from the top, cut at the sheet's height.
                    if isStatic { fields.frame(height: 520, alignment: .top).clipped() } else { ScrollView { fields }.frame(maxHeight: 520) }
                }
                .disabled(store.phase != .editing)
                if let failure = store.failure {
                    NoticeBox(tint: .orange) {
                        Text([failure.message, failure.recovery].compactMap { $0 }.joined(separator: ". ")).font(.castle(.body)).foregroundStyle(p.text)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .accessibilityIdentifier("containers-new-failure")
                }
                if case let .startFailed(_, message) = store.phase {
                    NoticeBox(tint: .orange) {
                        Text(NewContainerText.startFailed(store.displayName, message: message)).font(.castle(.body)).foregroundStyle(p.text)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .accessibilityIdentifier("containers-new-start-failed")
                }
            }
        } footer: {
            footer
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("containers-new-sheet")
        .onAppear { store.send(.onAppear) }
    }

    @Environment(\.isStaticRender) private var isStatic

    private var fields: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            imageCard
            nameCard
            section("Ports") { portsCard }
            section("Environment") { envCard }
            section("Volumes") { volumesCard }
            section("Payload") { payloadCard }
            section("Advanced") { advancedCard }
        }
        .padding(.bottom, CastleSpace.s)
    }

    // MARK: Cards

    private var imageCard: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            FormGroup {
                FormControlRow("Image", divider: false) {
                    CastleField("nginx:latest", label: "Image", text: Binding(get: { store.image }, set: { store.send(.imageChanged($0)) }), width: Self.fieldWidth)
                        .overlay { if store.imageProblem != nil { Capsule().strokeBorder(p.orange, lineWidth: 1) } }
                        .accessibilityIdentifier("containers-new-image")
                }
                ForEach(store.suggestions) { hub in
                    Button { store.send(.suggestionPicked(hub.name)) } label: {
                        HStack {
                            Text(hub.name).font(.castle(.body)).foregroundStyle(p.text)
                            if hub.official { Text("Official").font(.castle(.caption)).foregroundStyle(p.text2) }
                            Spacer()
                        }
                        .padding(.horizontal, CastleSpace.groupPadding).frame(minHeight: 28).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("containers-new-suggestion-\(hub.name)")
                }
                FormControlRow("Platform", help: store.platform == "linux/amd64" && Self.isAppleSilicon ? NewContainerText.amd64Help : nil) {
                    PopUp(options: NewContainerFeature.State.platforms, selection: store.platformIndex, label: "Platform", id: "containers-new-platform") {
                        store.send(.platformSelected($0))
                    }
                }
            }
            if let problem = store.imageProblem { ValidationMessage(problem).accessibilityIdentifier("containers-new-image-problem") }
        }
    }

    private var nameCard: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            FormGroup {
                FormControlRow("Name", divider: false) {
                    CastleField(NewContainerText.namePlaceholder, label: "Name", text: Binding(get: { store.name }, set: { store.send(.nameChanged($0)) }), width: Self.fieldWidth)
                        .overlay { if store.nameProblem != nil { Capsule().strokeBorder(p.orange, lineWidth: 1) } }
                        .accessibilityIdentifier("containers-new-name")
                }
                ToggleRow("Remove after stop", isOn: Binding(get: { store.autoRemove }, set: { store.send(.autoRemoveChanged($0)) }),
                          help: NewContainerText.removeAfterStopHelp, id: "containers-new-remove-after-stop")
                VStack(spacing: 0) {
                    Rectangle().fill(p.sep).frame(height: 0.5).padding(.leading, CastleSpace.groupPadding)
                    HStack(alignment: .center, spacing: CastleSpace.m) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text("Restart policy").font(.castle(.body)).foregroundStyle(p.text)
                            Text(NewContainerText.restartHelp).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: CastleSpace.s)
                        PopUp(options: NewContainerFeature.State.restartPolicies, selection: store.autoRemove ? 0 : store.restartIndex, label: "Restart policy",
                              id: "containers-new-restart") { store.send(.restartSelected($0)) }
                            .disabled(!store.restartEnabled).opacity(store.restartEnabled ? 1 : 0.5)
                    }
                    .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.s)
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
            if let problem = store.nameProblem { ValidationMessage(problem).accessibilityIdentifier("containers-new-name-problem") }
        }
    }

    private var portsCard: some View {
        let problems = store.portProblems
        return FormGroup {
            ForEach(Array(store.ports.enumerated()), id: \.element.id) { index, row in
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: CastleSpace.s) {
                        CastleField("8080", label: "Host port", text: Binding(get: { row.host }, set: { store.send(.portHostChanged(row.id, $0)) }), width: 90)
                            .accessibilityIdentifier("containers-new-port-\(index)-host")
                        Image(systemName: "arrow.right").font(.castle(.caption)).foregroundStyle(p.text2).accessibilityHidden(true)
                        CastleField("80", label: "Container port", text: Binding(get: { row.container }, set: { store.send(.portContainerChanged(row.id, $0)) }), width: 90)
                            .accessibilityIdentifier("containers-new-port-\(index)-container")
                        SegmentedChoice(NewContainerFeature.State.protocols, selection: row.proto == "udp" ? 1 : 0) {
                            store.send(.portProtoChanged(row.id, NewContainerFeature.State.protocols[$0]))
                        }
                        .fixedSize().accessibilityLabel("Protocol").accessibilityIdentifier("containers-new-port-\(index)-proto")
                        Spacer()
                        removeButton("Remove port", id: "containers-new-port-\(index)-remove") { store.send(.removePortTapped(row.id)) }
                    }
                    if let problem = problems[row.id] { ValidationMessage(problem).accessibilityIdentifier("containers-new-port-\(index)-problem") }
                }
                .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.xs)
            }
            addButton("Add Port", id: "containers-new-port-add") { store.send(.addPortTapped) }
            helpLine(NewContainerText.portsHelp)
        }
    }

    private var envCard: some View {
        let problems = store.envProblems
        return FormGroup {
            ForEach(Array(store.env.enumerated()), id: \.element.id) { index, row in
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: CastleSpace.s) {
                        CastleField("KEY", label: "Variable name", text: Binding(get: { row.key }, set: { store.send(.envKeyChanged(row.id, $0)) }), width: 150)
                            .accessibilityIdentifier("containers-new-env-\(index)-key")
                        Text("=").font(.castle(.body)).foregroundStyle(p.text2).accessibilityHidden(true)
                        CastleField("value", label: "Value", text: Binding(get: { row.value }, set: { store.send(.envValueChanged(row.id, $0)) }))
                            .accessibilityIdentifier("containers-new-env-\(index)-value")
                        removeButton("Remove variable", id: "containers-new-env-\(index)-remove") { store.send(.removeVariableTapped(row.id)) }
                    }
                    if let problem = problems[row.id] { ValidationMessage(problem).accessibilityIdentifier("containers-new-env-\(index)-problem") }
                }
                .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.xs)
            }
            addButton("Add Variable", id: "containers-new-env-add") { store.send(.addVariableTapped) }
            helpLine(NewContainerText.environmentHelp)
        }
    }

    private var volumesCard: some View {
        let problems = store.volumeProblems
        return FormGroup {
            ForEach(Array(store.volumes.enumerated()), id: \.element.id) { index, row in
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: CastleSpace.s) {
                        CastleField("volume or /Users/…", label: "Volume or Mac folder", text: Binding(get: { row.source }, set: { store.send(.volumeSourceChanged(row.id, $0)) }), width: 160)
                            .accessibilityIdentifier("containers-new-volume-\(index)-source")
                        Text(":").font(.castle(.body)).foregroundStyle(p.text2).accessibilityHidden(true)
                        CastleField("/data", label: "Path in the container", text: Binding(get: { row.target }, set: { store.send(.volumeTargetChanged(row.id, $0)) }))
                            .accessibilityIdentifier("containers-new-volume-\(index)-target")
                        removeButton("Remove volume", id: "containers-new-volume-\(index)-remove") { store.send(.removeVolumeTapped(row.id)) }
                    }
                    if let problem = problems[row.id] { ValidationMessage(problem).accessibilityIdentifier("containers-new-volume-\(index)-problem") }
                }
                .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.xs)
            }
            addButton("Add Volume or Folder", id: "containers-new-volume-add") { store.send(.addVolumeTapped) }
            helpLine(NewContainerText.volumesHelp)
        }
    }

    private var payloadCard: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            FormGroup {
                FormControlRow("Command", help: NewContainerText.commandHelp, divider: false) {
                    CastleField(NewContainerText.defaultPlaceholder, label: "Command", text: Binding(get: { store.command }, set: { store.send(.commandChanged($0)) }), width: Self.fieldWidth)
                        .accessibilityIdentifier("containers-new-command")
                }
                FormControlRow("Entrypoint", help: NewContainerText.entrypointHelp) {
                    CastleField(NewContainerText.defaultPlaceholder, label: "Entrypoint", text: Binding(get: { store.entrypoint }, set: { store.send(.entrypointChanged($0)) }), width: Self.fieldWidth)
                        .accessibilityIdentifier("containers-new-entrypoint")
                }
                FormControlRow("Working directory", help: NewContainerText.workingDirHelp) {
                    CastleField(NewContainerText.defaultPlaceholder, label: "Working directory", text: Binding(get: { store.workingDir }, set: { store.send(.workingDirChanged($0)) }), width: Self.fieldWidth)
                        .accessibilityIdentifier("containers-new-workdir")
                }
            }
            if let problem = store.workingDirProblem { ValidationMessage(problem).accessibilityIdentifier("containers-new-workdir-problem") }
        }
    }

    private var advancedCard: some View {
        FormGroup {
            ToggleRow("Privileged", isOn: Binding(get: { store.privileged }, set: { store.send(.privilegedChanged($0)) }),
                      help: NewContainerText.privilegedHelp, divider: false, id: "containers-new-privileged")
        }
    }

    // MARK: Footer

    @ViewBuilder private var footer: some View {
        Button { openURL(NewContainerText.helpURL) } label: { Image(systemName: "questionmark.circle") }
            .buttonStyle(.plain).foregroundStyle(p.text2).accessibilityLabel("Help").accessibilityIdentifier("containers-new-help")
        if let step = store.stepText {
            Text(step).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle).accessibilityIdentifier("containers-new-step")
        }
        Spacer()
        switch store.phase {
        case .startFailed:
            Button("Close") { store.send(.closeTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("containers-new-close")
            Button("Try Again") { store.send(.tryAgainTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction).accessibilityIdentifier("containers-new-try-again")
        default:
            Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                .disabled({ if case .starting = store.phase { return true }; return false }())
                .accessibilityIdentifier("containers-new-cancel")
            Button("Create") { store.send(.createTapped) }.buttonStyle(.castle(.secondary)).disabled(!store.canCreate).accessibilityIdentifier("containers-new-create")
            Button("Create & Start") { store.send(.createAndStartTapped) }.buttonStyle(.castle(.primary)).disabled(!store.canCreate).keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("containers-new-create-start")
        }
    }

    // MARK: Parts

    private func section<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text(title).font(.castle(.body, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader).padding(.top, CastleSpace.s)
            content()
        }
    }

    private func addButton(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: CastleSpace.xs) {
                Image(systemName: "plus").font(.castle(.caption, .semibold))
                Text(title).font(.castle(.body))
                Spacer()
            }
            .foregroundStyle(p.accent).padding(.horizontal, CastleSpace.groupPadding).frame(minHeight: CastleSpace.rowMinHeight).contentShape(Rectangle())
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }

    private func removeButton(_ label: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: "minus.circle").foregroundStyle(p.text2) }
            .buttonStyle(.plain).accessibilityLabel(label).accessibilityIdentifier(id)
    }

    private func helpLine(_ text: String) -> some View {
        Text(text).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, CastleSpace.groupPadding).padding(.bottom, CastleSpace.s).frame(maxWidth: .infinity, alignment: .leading)
    }

    static var isAppleSilicon: Bool {
        #if arch(arm64)
        true
        #else
        false
        #endif
    }
}

/// A pop-up of a few words: a menu in the app, its label alone in an offscreen render (menus are AppKit views the renderer cannot draw).
struct PopUp: View {
    let options: [String]
    let selection: Int
    let label: String
    let id: String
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
            face.fixedSize().accessibilityLabel(label).accessibilityValue(title).accessibilityIdentifier(id)
        } else {
            Menu {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Button { choose(index) } label: {
                        if index == selection { Label(option, systemImage: "checkmark") } else { Text(option) }
                    }
                }
            } label: { face }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel(label).accessibilityValue(title).accessibilityIdentifier(id)
        }
    }
}

extension View {
    /// Presents New Container from the Containers page's store (one line in `ContainersView`).
    public func newContainerSheet(_ store: Binding<StoreOf<NewContainerFeature>?>) -> some View {
        sheet(item: store) { NewContainerSheet(store: $0) }
    }
}
