import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

#if canImport(AppKit)
import AppKit
#endif

/// The New Machine and Edit Machine sheet. Layout follows Castle's `NewDeviceSheet`: a title, grouped form rows, a foot with Cancel and the primary button.
public struct MachineSheetView: View {
    @Bindable var store: StoreOf<MachineSheetFeature>
    @Environment(\.palette) private var p
    /// False in snapshots: an offscreen render does not draw a ScrollView.
    let scrolls: Bool

    /// Advanced (runtime, VM type, architecture, Kubernetes, Rosetta, mounts, the command) is folded on a new machine; an edit shows it.
    @State private var advanced: Bool

    public init(store: StoreOf<MachineSheetFeature>, scrolls: Bool = true, advancedOpen: Bool? = nil) {
        self.store = store
        self.scrolls = scrolls
        _advanced = State(initialValue: advancedOpen ?? !store.isNew)
    }

    static let fixedHint = "Fixed when the machine was created."

    public var body: some View {
        SheetSurface(title: store.title, width: 470) {
            switch store.load {
            case .loading:
                HStack(spacing: CastleSpace.s) {
                    IndeterminateMeter().frame(width: 120)
                    Text("Reading this Mac…").font(.castle(.body)).foregroundStyle(p.text2)
                }
                .frame(maxWidth: .infinity, minHeight: 160).accessibilityIdentifier("machines-sheet-loading")
            case let .failed(words):
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    Text("Could not read this Mac").font(.castle(.callout, .semibold)).foregroundStyle(p.text)
                    Text(words).font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier("machines-sheet-load-error")
                    Button("Try again") { store.send(.retryTapped) }.buttonStyle(.castle(.secondary)).accessibilityIdentifier("machines-sheet-retry")
                }
                .frame(maxWidth: .infinity, minHeight: 160, alignment: .leading)
            case .ready:
                switch store.phase {
                case .form:
                    if scrolls { ScrollView { form.padding(.bottom, CastleSpace.s) }.frame(maxHeight: 520) } else { form }
                case .creating, .failed:
                    progress
                }
            }
        } footer: {
            switch store.phase {
            case .form: footer
            case .creating: creatingFooter
            case .failed: failedFooter
            }
        }
        .confirmOverlay(isPresented: store.confirm != nil) { confirmDialog }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("machines-sheet")
        .task { store.send(.onAppear) }
    }

    // MARK: Form

    /// OrbStack's shape: the name and three sizes first, the docker commands choice, how long it takes, then Advanced (ux-r1-create-15).
    private var form: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            FormGroup {
                if store.isNew {
                    LabelledField("Name", text: Binding(get: { store.config.name }, set: { store.send(.nameChanged($0)) }), placeholder: "work",
                                  help: "Lower case letters, digits and dashes.", problem: store.nameProblem, id: "machines-sheet-name")
                        .padding(CastleSpace.groupPadding)
                } else {
                    readOnly("Name", store.config.name, id: "machines-sheet-name", divider: false)
                }
                SliderRow("CPUs", value: Binding(get: { Double(store.config.cpus) }, set: { store.send(.cpusChanged(Int($0))) }),
                          in: range(store.cpuRange), help: "This Mac has \(store.host?.cpuCount ?? 0).", id: "machines-sheet-cpus") { "\(Int($0))" }
                SliderRow("Memory", value: Binding(get: { store.config.memoryGiB }, set: { store.send(.memoryChanged(Int($0))) }),
                          in: range(store.memoryRange), help: "This Mac has \(store.memoryRange.upperBound) GB.", id: "machines-sheet-memory") { "\(Int($0)) GB" }
                SliderRow("Disk", value: Binding(get: { Double(store.config.diskGiB) }, set: { store.send(.diskChanged(Int($0))) }),
                          in: range(store.diskRange), step: 5,
                          help: store.diskWarning ?? (store.isNew ? "Space for images and volumes." : "A disk can grow but not shrink."), id: "machines-sheet-disk") { "\(Int($0)) GB" }
            }
            engineGroup
            if store.isNew {
                FormGroup {
                    ToggleRow("Use this machine for docker commands in Terminal", isOn: Binding(get: { store.config.activate }, set: { store.send(.activateToggled($0)) }),
                              help: store.state.activateHelp, divider: false, id: "machines-sheet-activate")
                }
            }
            if let estimate = store.estimate {
                Label(estimate, systemImage: "clock").font(.castle(.caption)).foregroundStyle(p.text2)
                    .padding(.leading, CastleSpace.xs).accessibilityIdentifier("machines-sheet-estimate")
            }
            Button { advanced.toggle() } label: {
                HStack(spacing: CastleSpace.xs) {
                    Image(systemName: advanced ? "chevron.down" : "chevron.right").font(.system(size: 10, weight: .semibold))
                    Text("Advanced").font(.castle(.body, .semibold))
                }
                .foregroundStyle(p.text).contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityValue(advanced ? "open" : "closed").accessibilityIdentifier("machines-sheet-advanced")
            if advanced { advancedGroups }
        }
    }

    @ViewBuilder
    private var advancedGroups: some View {
        FormGroup {
            if store.isNew {
                PopUpRow("Runtime", options: ContainerRuntime.allCases.map(MachineWords.runtime), selection: index(store.config.runtime, ContainerRuntime.allCases) { .runtimeChanged($0) }, divider: false, id: "machines-sheet-runtime")
                PopUpRow("Architecture", options: MachineArch.allCases.map(Self.archWord), selection: index(store.config.arch, MachineArch.allCases) { .archChanged($0) }, id: "machines-sheet-arch")
            } else {
                readOnly("Runtime", MachineWords.runtime(store.config.runtime), id: "machines-sheet-runtime", divider: false)
                readOnly("Architecture", Self.archWord(store.config.arch), id: "machines-sheet-arch")
            }
        }
        FormGroup("Kubernetes") {
            ToggleRow("Kubernetes", isOn: Binding(get: { store.config.kubernetes }, set: { store.send(.kubernetesToggled($0)) }), divider: false, id: "machines-sheet-kubernetes")
            if store.config.kubernetes {
                LabelledField("Kubernetes version", text: Binding(get: { store.config.kubernetesVersion ?? "" }, set: { store.send(.kubernetesVersionChanged($0)) }),
                              placeholder: "Colima's default", id: "machines-sheet-kubernetes-version").padding(CastleSpace.groupPadding)
            }
        }
        mounts
        summary
    }

    /// The engine (D-039): three choices with what each is for, an unavailable one off with the reason, Install Krunkit when only the program
    /// is missing, Rosetta under Compatibility only. An existing machine shows its engine read-only.
    @ViewBuilder
    private var engineGroup: some View {
        FormGroup("Engine") {
            if store.isNew {
                ForEach(Array([VMType.krunkit, .vz, .qemu].enumerated()), id: \.offset) { index, type in
                    engineOption(type, divider: index > 0)
                    if type == .krunkit, store.engine.showsInstall || store.engine.showsCopyCommand || store.engine.install != nil {
                        EngineLineView(store: store.scope(state: \.engine, action: \.engine), idPrefix: "machines-sheet-engine", alignment: .leading, inForm: true)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.leading, CastleSpace.groupPadding + 22).padding(.trailing, CastleSpace.groupPadding).padding(.bottom, CastleSpace.s)
                    }
                    if type == .vz, store.config.vmType == .vz {
                        ToggleRow("Rosetta", isOn: Binding(get: { store.config.vzRosetta }, set: { store.send(.rosettaToggled($0)) }),
                                  help: store.rosettaAllowed ? "Runs Intel (amd64) images faster." : "Needs an Apple silicon guest.", id: "machines-sheet-rosetta")
                            .opacity(store.rosettaAllowed ? 1 : 0.5).disabled(!store.rosettaAllowed)
                    }
                }
            } else {
                FormControlRow("Engine", help: EngineWords.fixedNote, divider: false) {
                    Text(EngineWords.name(store.config.vmType)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).fixedSize()
                }
                .accessibilityElement(children: .combine).accessibilityIdentifier("machines-sheet-engine-fixed")
                if store.config.vmType == .vz {
                    readOnly("Rosetta", store.config.vzRosetta ? "On" : "Off", id: "machines-sheet-rosetta")
                }
            }
        }
    }

    private func engineOption(_ type: VMType, divider: Bool) -> some View {
        let unavailable = store.state.engineUnavailable(type)
        let selected = store.config.vmType == type
        let recommended = type == .krunkit && (store.engine.capability.map { $0.isEligible || $0.canInstallKrunkit } ?? false)
        return Button { store.send(.vmTypeChanged(type)) } label: {
            FormControlRow(EngineWords.name(type) + (recommended ? " · recommended" : ""), help: unavailable ?? EngineWords.purpose(type), divider: divider) {
                Image(systemName: selected ? "checkmark.circle.fill" : "circle").font(.system(size: 15))
                    .foregroundStyle(selected ? p.accent : p.text3)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).disabled(unavailable != nil).opacity(unavailable == nil ? 1 : 0.5)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
        .accessibilityValue(selected ? "selected" : (unavailable ?? "not selected"))
        .accessibilityIdentifier("machines-sheet-engine-\(type.rawValue)")
    }

    private var mounts: some View {
        FormGroup("Mounts") {
            if store.isNew {
                PopUpRow("Mount type", options: store.mountTypes.map(MachineWords.mountType), selection: index(store.config.mountType, store.mountTypes) { .mountTypeChanged($0) },
                         help: store.config.vmType == .krunkit ? "Krunkit shares folders with sshfs." : (store.config.vmType == .qemu ? "virtiofs needs Apple Virtualization." : nil), divider: false, id: "machines-sheet-mounttype")
            } else {
                readOnly("Mount type", MachineWords.mountType(store.config.mountType), id: "machines-sheet-mounttype", divider: false)
            }
            ForEach(Array(store.config.mounts.enumerated()), id: \.offset) { i, mount in
                FormControlRow(mount.location) {
                    HStack(spacing: CastleSpace.s) {
                        Text("Writable").font(.castle(.caption)).foregroundStyle(p.text2)
                        CastleSwitch(isOn: mount.writable, label: "Writable, \(mount.location)") { store.send(.mountWritableToggled(i)) }
                            .accessibilityIdentifier("machines-sheet-mount-\(i)-writable")
                        Button { store.send(.removeMountTapped(i)) } label: { Image(systemName: "minus.circle") }
                            .buttonStyle(.plain).foregroundStyle(p.text2).accessibilityLabel("Remove \(mount.location)").accessibilityIdentifier("machines-sheet-mount-\(i)-remove")
                    }
                }
                .accessibilityIdentifier("machines-sheet-mount-\(i)")
            }
            FormControlRow("Add a folder") {
                HStack(spacing: CastleSpace.s) {
                    CastleField("/Users/you/code", label: "Folder to share", text: Binding(get: { store.newMountPath }, set: { store.send(.newMountPathChanged($0)) }), width: 240)
                        .accessibilityIdentifier("machines-sheet-mount-new-field")
                    Button("Add") { store.send(.addMountTapped) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                        .disabled(store.newMountPath.trimmingCharacters(in: .whitespaces).isEmpty).accessibilityIdentifier("machines-sheet-mount-add")
                }
            }
        }
    }

    private var summary: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text("Command").font(.castle(.caption, .semibold)).foregroundStyle(p.text2).padding(.leading, CastleSpace.xs)
            Text(store.hasChanges ? MachineFlags.summaryLayout(store.summary) : "No changes yet.")
                .font(.castle(.caption).monospaced()).foregroundStyle(p.text).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding(CastleSpace.s)
                .background(RoundedRectangle(cornerRadius: CastleRadius.snap(CastleRadius.card)).fill(p.fill))
                .accessibilityLabel("Command").accessibilityValue(store.hasChanges ? store.summary : "No changes yet.")
                .accessibilityIdentifier("machines-sheet-summary")
            if store.hasChanges {
                CopyButton("Copy command", symbol: "doc.on.doc", id: "machines-sheet-summary-copy", size: .small, action: { copy(store.summary) })
            }
        }
    }

    private var footer: some View {
        VStack(alignment: .trailing, spacing: CastleSpace.xs) {
            if let note = store.startNote {
                Text(note).font(.castle(.caption)).foregroundStyle(p.text2)
                    .frame(maxWidth: .infinity, alignment: .trailing).accessibilityIdentifier("machines-sheet-restart-note")
            }
            HStack(spacing: CastleSpace.s) {
                if let error = store.saveError {
                    Text(error).font(.castle(.caption)).foregroundStyle(p.orangeInk).lineLimit(3).accessibilityIdentifier("machines-sheet-error")
                }
                Spacer()
                // While a machine is being made or changed the sheet stays: closing it would stop `colima start` part-way.
                Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                    .disabled(store.isSaving).accessibilityIdentifier("machines-sheet-cancel")
                Button(store.isSaving ? (store.isNew ? "Creating…" : "Applying changes…") : store.saveTitle) { store.send(.saveTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                    .disabled(!store.canSave).accessibilityIdentifier("machines-sheet-save")
            }
        }
        .interactiveDismissDisabled(store.isSaving)
    }

    // MARK: Create progress (T4, T5, T9, T10)

    /// The steps, the time, Colima's latest line; on a failure the failed step in red, Colima's message and what to do.
    private var progress: some View {
        let facts = store.state.createFacts
        return VStack(alignment: .leading, spacing: CastleSpace.m) {
            StepProgressView(rows: facts.rows, line: facts.line, fraction: facts.fraction, total: facts.total, idPrefix: "machines-create")
            if case let .failed(error) = store.phase {
                VStack(alignment: .leading, spacing: CastleSpace.xs) {
                    Text(Sentences.ended(error.message)).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled).accessibilityIdentifier("machines-create-error")
                    Text(CreateProgressFacts.whatToDo(facts.failedStep)).font(.castle(.body)).foregroundStyle(p.text2)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("machines-create-what-to-do")
                }
            } else {
                Text(store.state.hideNote).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("machines-create-note")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-create-progress")
    }

    private var creatingFooter: some View {
        HStack(spacing: CastleSpace.s) {
            Spacer()
            Button("Cancel…") { store.send(.stopCreatingTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("machines-create-cancel")
            Button("Hide") { store.send(.hideTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("machines-create-hide")
        }
        .interactiveDismissDisabled(true)
    }

    private var failedFooter: some View {
        HStack(spacing: CastleSpace.s) {
            Button("Copy Log") { _ = copy(store.operation?.progress.joined(separator: "\n") ?? "") }.buttonStyle(.castle(.secondary))
                .accessibilityIdentifier("machines-create-copy-log")
            Spacer()
            Button("Close") { store.send(.closeTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("machines-create-close")
            Button("Try Again") { store.send(.tryAgainTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("machines-create-retry")
        }
    }

    @ViewBuilder
    private var confirmDialog: some View {
        switch store.confirm {
        case .stopCreating:
            ConfirmDialog("Stop creating \(store.config.name)?", message: "The partly made machine is deleted.", confirmTitle: "Stop and Delete",
                          cancelTitle: "Keep Creating", isDestructive: true, id: "machines-create-cancel-dialog",
                          confirm: { store.send(.stopCreatingConfirmed) }, cancel: { store.send(.keepCreatingTapped) })
        case .deleteAndTryAgain:
            ConfirmDialog("Delete the partly made \(store.config.name) and try again?", message: "Colima left part of the machine behind; it is deleted first.",
                          confirmTitle: "Delete and Try Again", isDestructive: true, id: "machines-create-retry-dialog",
                          confirm: { store.send(.deleteAndTryAgainConfirmed) }, cancel: { store.send(.keepCreatingTapped) })
        case let .kubernetes(notice):
            // The one notice, the same words as the Kubernetes pages and the Info row (T2, T4).
            ConfirmDialog(notice.title, message: notice.message, confirmTitle: notice.confirmTitle, id: notice.dialogID("machines-sheet"),
                          confirm: { store.send(.kubernetesConfirmed) }, cancel: { store.send(.keepCreatingTapped) })
        case nil:
            EmptyView()
        }
    }

    // MARK: Helpers

    private func readOnly(_ term: String, _ value: String, id: String, divider: Bool = true) -> some View {
        FormControlRow(term, help: Self.fixedHint, divider: divider) {
            Text(value).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle).frame(maxWidth: 300, alignment: .trailing)
        }
        .accessibilityElement(children: .combine).accessibilityIdentifier(id)
    }

    private func range(_ r: ClosedRange<Int>) -> ClosedRange<Double> { Double(r.lowerBound)...Double(max(r.upperBound, r.lowerBound + 1)) }

    private func index<T: Equatable>(_ value: T, _ all: [T], _ action: @escaping (T) -> MachineSheetFeature.Action) -> Binding<Int> {
        Binding(get: { all.firstIndex(of: value) ?? 0 }, set: { store.send(action(all[$0])) })
    }

    static func archWord(_ arch: MachineArch) -> String {
        switch arch {
        case .host: "This Mac"
        case .aarch64: "arm64"
        case .x86_64: "x86_64"
        }
    }

    private func copy(_ text: String) -> Bool { Pasteboard.copy(text) }
}

/// A term and a pop-up menu of choices (OrbStack's form rows use pop-ups, not segments).
struct PopUpRow: View {
    @Environment(\.palette) private var p
    let term: String
    let options: [String]
    @Binding var selection: Int
    var help: String?
    var divider = true
    let id: String

    init(_ term: String, options: [String], selection: Binding<Int>, help: String? = nil, divider: Bool = true, id: String) {
        self.term = term; self.options = options; self._selection = selection; self.help = help; self.divider = divider; self.id = id
    }

    var body: some View {
        FormControlRow(term, help: help, divider: divider) {
            Menu {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Button(option) { selection = index }
                }
            } label: {
                HStack(spacing: CastleSpace.xs) {
                    Text(options.indices.contains(selection) ? options[selection] : "").font(.castle(.body)).foregroundStyle(p.text)
                    Image(systemName: "chevron.up.chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(p.text2)
                }
                .padding(.horizontal, CastleSpace.s).frame(height: 24)
                .background(RoundedRectangle(cornerRadius: CastleRadius.control, style: .continuous).fill(p.fill))
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel(term).accessibilityValue(options.indices.contains(selection) ? options[selection] : "")
            .accessibilityIdentifier(id)
        }
    }
}
