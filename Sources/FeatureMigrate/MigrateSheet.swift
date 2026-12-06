import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Migrate from Docker Desktop sheet (OrbStack's File > Migrate from Docker Desktop…, in this app's sheet style: SheetSurface, FormCard
/// rows with switches, StepProgressView while copying). AX ids `migrate-*`.
public struct MigrateSheet: View {
    let store: StoreOf<MigrateFeature>
    @Environment(\.palette) private var p
    /// The failed items whose Details are open (by their number in the list).
    @State private var shownDetails: Set<Int>

    public init(store: StoreOf<MigrateFeature>, detailsOpen: Set<Int> = []) {
        self.store = store
        _shownDetails = State(initialValue: detailsOpen)
    }

    public var body: some View {
        SheetSurface(title: MigrateWords.title, message: MigrateWords.message, help: MigrateWords.helpURL) {
            content
        } footer: {
            footer
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("migrate")
        .task { if store.phase == .finding { store.send(.onAppear) } }
    }

    // MARK: Content

    @ViewBuilder
    private var content: some View {
        switch store.phase {
        case .finding: busy(MigrateWords.finding, id: "migrate-finding")
        case .reading: busy(MigrateWords.reading, id: "migrate-reading")
        case .notInstalled: notice(MigrateWords.notInstalledTitle, MigrateWords.notInstalledLine, id: "migrate-not-installed", tint: .gray)
        case .notRunning: notice(MigrateWords.notRunningTitle, MigrateWords.notRunningLine, id: "migrate-not-running", tint: .orange)
        case .noMachine: notice(MigrateWords.noMachineTitle, MigrateWords.noMachineLine, id: "migrate-no-machine", tint: .orange)
        case .readFailed(let message): notice(MigrateWords.readFailedTitle, message, id: "migrate-read-failed", tint: .orange)
        case .ready:
            if store.inventory?.isEmpty == true {
                notice(MigrateWords.nothingTitle, MigrateWords.nothingLine, id: "migrate-nothing", tint: .gray)
            } else {
                choose
            }
        case .copying: progress
        case .finished: result
        }
    }

    private func busy(_ text: String, id: String) -> some View {
        HStack(spacing: CastleSpace.s) {
            ProgressView().controlSize(.small)
            Text(text).font(.castle(.body)).foregroundStyle(p.text2)
        }
        .frame(maxWidth: .infinity, minHeight: 80, alignment: .leading)
        .accessibilityElement(children: .combine).accessibilityIdentifier(id)
    }

    private func notice(_ title: String, _ line: String, id: String, tint: Tone) -> some View {
        NoticeBox(tint: tint) {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text(title).font(.castle(.body, .semibold)).foregroundStyle(p.text)
                Text(line).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine).accessibilityIdentifier(id)
    }

    private var choose: some View {
        let machine = store.machine ?? DefaultMachine.name
        let plan = store.plan
        return VStack(alignment: .leading, spacing: CastleSpace.m) {
            FormCard {
                SheetFormRow(MigrateWords.copyInto, divider: false) {
                    MachinePopUp(machines: store.machines, selection: machine) { store.send(.machineSelected($0)) }
                }
                .accessibilityElement(children: .contain).accessibilityIdentifier("migrate-machine-row")
                ForEach(MigrationKind.allCases, id: \.self) { kind in
                    let own = store.state.plan(of: kind)
                    SheetFormRow(MigrateWords.kindTitle(kind), help: MigrateWords.kindLine(kind, plan: own, skipped: own.skipped.count, machine: machine),
                                 height: SheetFormRow<EmptyView>.switchHeight) {
                        CastleSwitch(isOn: store.kinds.contains(kind), label: MigrateWords.kindTitle(kind)) { store.send(.kindToggled(kind)) }
                            .accessibilityIdentifier("migrate-kind-\(kind.rawValue)")
                    }
                    .accessibilityElement(children: .contain).accessibilityIdentifier("migrate-kind-\(kind.rawValue)-row")
                }
            }
            if !plan.skipped.isEmpty {
                Text(MigrateWords.skipped(plan.skipped.map(\.name), machine: machine)).font(.castle(.caption)).foregroundStyle(p.text2)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("migrate-skipped")
            }
            if !plan.warnings.isEmpty {
                NoticeBox(tint: .orange) {
                    VStack(alignment: .leading, spacing: CastleSpace.xs) {
                        ForEach(Array(plan.warnings.enumerated()), id: \.offset) { _, warning in
                            Text(warning).font(.castle(.caption)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .accessibilityElement(children: .combine).accessibilityIdentifier("migrate-warnings")
            }
            Text(MigrateWords.untouched).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("migrate-untouched")
        }
    }

    static func rows(_ state: MigrateFeature.State) -> [StepRow] {
        MigrationKind.allCases.compactMap { kind in
            let items = state.items(kind)
            guard !items.isEmpty else { return nil }
            let first = state.items.firstIndex { $0.kind == kind } ?? 0
            let finished = items.filter { state.outcomes[$0.id] != nil }
            let failed = items.filter { if case .failed = state.outcomes[$0.id] { true } else { false } }.count
            let status: StepRow.Status
            if finished.count == items.count {
                status = failed > 0 || items.contains { state.outcomes[$0.id] == .notCopied } ? .failed : .done
            } else if state.current?.kind == kind {
                status = .running
            } else {
                // Not reached yet (or a failed item waiting for Try Again, EV3-05).
                status = state.index > first && !items.contains { state.outcomes[$0.id] == nil } ? .failed : .waiting
            }
            let done = finished.filter { state.outcomes[$0.id] != .notCopied }.count
            return StepRow(title: MigrateWords.stepTitle(kind, status: status, done: done, total: items.count,
                                                         failed: items.count - items.filter { state.outcomes[$0.id] == .copied }.count, bytes: state.bytes),
                           status: status)
        }
    }

    private var progress: some View {
        let machine = store.machine ?? DefaultMachine.name
        let current = store.current
        let fraction: Double? = current.flatMap { $0.size > 0 && store.bytes > 0 ? min(1, Double(store.bytes) / Double($0.size)) : nil }
        return VStack(alignment: .leading, spacing: CastleSpace.m) {
            Text(MigrateWords.copyingTitle(machine)).font(.castle(.body, .semibold)).foregroundStyle(p.text).accessibilityIdentifier("migrate-progress-title")
            StepProgressView(rows: Self.rows(store.state), line: nil, fraction: fraction, total: MigrateWords.total(store.index, of: store.items.count), idPrefix: "migrate")
            if let current {
                Text(current.name).font(.castle(.caption).monospaced()).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
                    .accessibilityIdentifier("migrate-current")
            }
        }
    }

    private var result: some View {
        let machine = store.machine ?? DefaultMachine.name
        let failed = store.items.compactMap { item -> MigrateWords.Failure? in
            if case .failed(let message) = store.outcomes[item.id] { return MigrateWords.failure(item.name, kind: item.kind, message: message, machine: machine) }
            return nil
        }
        let notCopied = store.items.filter { store.outcomes[$0.id] == .notCopied }.map(\.name)
        let skipped = store.plan.skipped.map(\.name)
        return VStack(alignment: .leading, spacing: CastleSpace.s) {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: failed.isEmpty && notCopied.isEmpty ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .foregroundStyle(failed.isEmpty && notCopied.isEmpty ? p.green : p.orange)
                Text(MigrateWords.resultTitle(machine: machine, failed: failed.count, cancelled: !notCopied.isEmpty)).font(.castle(.body, .semibold)).foregroundStyle(p.text)
                    .accessibilityIdentifier("migrate-result-title")
            }
            StepProgressView(rows: Self.rows(store.state), line: nil, fraction: nil, total: "", idPrefix: "migrate")
            Text(MigrateWords.resultLine(copied: store.copiedCount, total: store.items.count)).font(.castle(.body)).foregroundStyle(p.text2)
                .accessibilityIdentifier("migrate-result-line")
            if !failed.isEmpty {
                NoticeBox(tint: .orange) {
                    VStack(alignment: .leading, spacing: CastleSpace.xs) {
                        ForEach(Array(failed.enumerated()), id: \.offset) { index, failure in
                            failureView(failure, number: index + 1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .accessibilityElement(children: .contain).accessibilityIdentifier("migrate-failed")
            }
            if !notCopied.isEmpty {
                Text(MigrateWords.notCopied(notCopied)).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("migrate-not-copied")
            }
            if !skipped.isEmpty {
                Text(MigrateWords.skipped(skipped, machine: machine)).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("migrate-skipped")
            }
        }
    }

    /// One failed item: the cause in plain words, what to do, and Docker's own message under Details (EV3-05).
    private func failureView(_ failure: MigrateWords.Failure, number: Int) -> some View {
        let open = shownDetails.contains(number)
        return VStack(alignment: .leading, spacing: 2) {
            Text(failure.line).font(.castle(.caption, .medium)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("migrate-failed-\(number)")
            Text(failure.whatToDo).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("migrate-failed-\(number)-what-to-do")
            Button(open ? MigrateWords.hideDetails : MigrateWords.details) {
                if open { shownDetails.remove(number) } else { shownDetails.insert(number) }
            }
            .buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize()
            .accessibilityIdentifier("migrate-failed-\(number)-details-toggle")
            if open {
                Text(failure.details).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text2)
                    .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("migrate-failed-\(number)-details")
            }
        }
    }

    // MARK: Footer

    @ViewBuilder
    private var footer: some View {
        Spacer()
        switch store.phase {
        case .finished:
            if store.canRetry {
                Button(MigrateWords.tryAgain) { store.send(.retryFailedTapped) }.buttonStyle(.castle(.secondary))
                    .help("Copy the items that failed again; the ones already copied are skipped.")
                    .accessibilityIdentifier("migrate-try-again")
            }
            Button(MigrateWords.done) { store.send(.doneTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction).accessibilityIdentifier("migrate-done")
        case .copying:
            Button(store.cancelRequested ? MigrateWords.stopping : MigrateWords.cancel) { store.send(.cancelTapped) }
                .buttonStyle(.castle(.secondary)).disabled(store.cancelRequested).keyboardShortcut(.cancelAction).accessibilityIdentifier("migrate-cancel")
        case .notInstalled, .notRunning, .noMachine, .readFailed:
            Button(MigrateWords.cancel) { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("migrate-cancel")
            Button(MigrateWords.checkAgain) { store.send(.checkAgainTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("migrate-check-again")
        case .finding, .reading, .ready:
            Button(MigrateWords.cancel) { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("migrate-cancel")
            Button(MigrateWords.copy) { store.send(.copyTapped) }.buttonStyle(.castle(.primary)).disabled(!store.canCopy).keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("migrate-copy")
        }
    }
}

/// The machine pop-up: a menu in the app, its label alone in an offscreen render (menus are AppKit views the renderer cannot draw).
struct MachinePopUp: View {
    let machines: [String]
    let selection: String
    let choose: (String) -> Void
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        let face = HStack(spacing: CastleSpace.xs) {
            StatusDot(.green)
            Text(selection).font(.castle(.body)).foregroundStyle(p.text)
            Image(systemName: "chevron.up.chevron.down").font(.castle(.caption)).foregroundStyle(p.text2)
        }
        if isStatic {
            face.fixedSize().accessibilityLabel(MigrateWords.copyInto).accessibilityValue(selection).accessibilityIdentifier("migrate-machine")
        } else {
            Menu {
                ForEach(machines, id: \.self) { name in
                    Button { choose(name) } label: {
                        if name == selection { Label(name, systemImage: "checkmark") } else { Text(name) }
                    }
                }
            } label: { face }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel(MigrateWords.copyInto).accessibilityValue(selection).accessibilityIdentifier("migrate-machine")
        }
    }
}
