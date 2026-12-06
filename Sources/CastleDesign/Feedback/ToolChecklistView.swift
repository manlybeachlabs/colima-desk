import SwiftUI

/// "What Colima Desk needs" (D-040, T14) as plain values: the title, the lead, one row per tool, Install with Homebrew, Show Output; without
/// Homebrew the two commands to copy. First run's tools step and the not-installed pages (Machines, Commands) fill it from their state, so the
/// three read and look the same.
public struct ToolChecklistModel: Equatable {
    public enum RowState: Equatable {
        /// The found version and path ("0.10.3 · /opt/homebrew/bin/colima"); nil right after this run installed it.
        case installed(String?)
        case missing
        case skipped
        case waiting
        /// Homebrew's last line.
        case installing(String?)
        case failed(String)

        public var word: String {
            switch self {
            case .installed: "installed"
            case .missing: "missing"
            case .skipped: "skipped"
            case .waiting: "waiting"
            case .installing: "installing"
            case .failed: "failed"
            }
        }
    }

    public struct Row: Equatable, Identifiable {
        /// The tool's id in the accessibility ids (`colima`, `docker`, `krunkit`).
        public var id: String
        public var title: String
        public var help: String
        public var state: RowState
        /// Krunkit's row: the engine choice under it (Use Apple Virtualization instead, or Skipped with Use Krunkit).
        public var engineChoice: Bool
        public init(id: String, title: String, help: String, state: RowState, engineChoice: Bool = false) {
            self.id = id; self.title = title; self.help = help; self.state = state; self.engineChoice = engineChoice
        }
    }

    /// No Homebrew: the sentence and the two commands (Homebrew's own install, then `brew install …`).
    public struct NoBrew: Equatable {
        public var sentence: String
        public var brewCommand: String
        public var installCommand: String
        public init(sentence: String, brewCommand: String, installCommand: String) { self.sentence = sentence; self.brewCommand = brewCommand; self.installCommand = installCommand }
    }

    /// The engine choice's words (D-039).
    public struct EngineWords: Equatable {
        public var useVZ: String
        public var useKrunkit: String
        public var skipped: String
        public var detailsTitle: String
        public var details: [String]
        public init(useVZ: String, useKrunkit: String, skipped: String, detailsTitle: String, details: [String]) {
            self.useVZ = useVZ; self.useKrunkit = useKrunkit; self.skipped = skipped; self.detailsTitle = detailsTitle; self.details = details
        }
    }

    public var title: String
    public var lead: String
    public var rows: [Row]
    public var noBrew: NoBrew?
    /// The primary button's title ("Install with Homebrew", "Try Again"); nil when there is nothing to install.
    public var installTitle: String?
    public var installing: Bool
    public var checking: Bool
    public var log: [String]
    public var showsOutput: Bool
    public var copiedCommand: String?
    public var engine: EngineWords

    public init(title: String, lead: String, rows: [Row], noBrew: NoBrew? = nil, installTitle: String?, installing: Bool = false, checking: Bool = false,
                log: [String] = [], showsOutput: Bool = false, copiedCommand: String? = nil, engine: EngineWords) {
        self.title = title; self.lead = lead; self.rows = rows; self.noBrew = noBrew; self.installTitle = installTitle; self.installing = installing
        self.checking = checking; self.log = log; self.showsOutput = showsOutput; self.copiedCommand = copiedCommand; self.engine = engine
    }
}

/// What the list's buttons do.
public struct ToolChecklistActions {
    public var install: () -> Void
    public var checkAgain: () -> Void
    public var cancel: () -> Void
    public var toggleOutput: () -> Void
    public var copy: (String) -> Void
    public var useVZ: () -> Void
    public var useKrunkit: () -> Void
    public init(install: @escaping () -> Void = {}, checkAgain: @escaping () -> Void = {}, cancel: @escaping () -> Void = {}, toggleOutput: @escaping () -> Void = {},
                copy: @escaping (String) -> Void = { _ in }, useVZ: @escaping () -> Void = {}, useKrunkit: @escaping () -> Void = {}) {
        self.install = install; self.checkAgain = checkAgain; self.cancel = cancel; self.toggleOutput = toggleOutput; self.copy = copy
        self.useVZ = useVZ; self.useKrunkit = useKrunkit
    }
}

/// The list itself: the same title, lead, card, type and spacing as first run's checklist. One row per tool (installed: version and path,
/// quiet; missing; while installing: its state and Homebrew's last line), Install with Homebrew (only when pressed), Show Output, Cancel; without
/// Homebrew the commands to copy and Check Again.
/// AX ids (`<p>` is `idPrefix`: `first-run` on first run, `machines`, `commands`): `<p>-tools`, `<p>-tools-title`, `<p>-tools-lead`,
/// `<p>-tool-<tool>` (value: its state), `<p>-tool-<tool>-state`, `-found`, `-line`, `-error`, `-use-vz`, `-use-krunkit`, `-skipped`, `-info`,
/// `-popover`; `<p>-tools-install`, `-check`, `-cancel`, `-output-toggle`, `-output`, `-no-brew`, `-brew-command`, `-install-command`,
/// `-copy-brew`, `-copy-install`.
public struct ToolChecklistView: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @State private var infoShown = false
    let model: ToolChecklistModel
    let idPrefix: String
    let actions: ToolChecklistActions

    public init(_ model: ToolChecklistModel, idPrefix: String, actions: ToolChecklistActions) {
        self.model = model; self.idPrefix = idPrefix; self.actions = actions
    }

    public var body: some View {
        VStack(spacing: CastleSpace.l) {
            VStack(spacing: CastleSpace.xs) {
                Text(model.title).font(.castle(.largeTitle, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("\(idPrefix)-tools-title")
                Text(model.lead)
                    .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 520).accessibilityIdentifier("\(idPrefix)-tools-lead")
            }
            RowsCard {
                ForEach(Array(model.rows.enumerated()), id: \.element.id) { index, row in
                    self.row(row, divider: index > 0)
                }
            }
            .frame(maxWidth: 520)
            if let noBrew = model.noBrew {
                noBrewView(noBrew)
            } else {
                buttons
            }
            if !model.log.isEmpty { output }
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("\(idPrefix)-tools")
        .modifier(ToolChecklistCenteredScroll())
    }

    // MARK: Rows

    @ViewBuilder
    private func row(_ row: ToolChecklistModel.Row, divider: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            FormControlRow(row.title, help: row.help, divider: divider) {
                trailing(row)
            }
            if let under = underLine(row) {
                under
                    .padding(.horizontal, CastleSpace.groupPadding).padding(.bottom, CastleSpace.s).padding(.top, -CastleSpace.xs)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(row.title)
        .accessibilityValue(row.state.word)
        .accessibilityIdentifier("\(idPrefix)-tool-\(row.id)")
    }

    @ViewBuilder
    private func trailing(_ row: ToolChecklistModel.Row) -> some View {
        let id = "\(idPrefix)-tool-\(row.id)-state"
        switch row.state {
        case .installed:
            HStack(spacing: CastleSpace.xs) {
                Text("Installed").font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier(id)
                Image(systemName: "checkmark.circle.fill").foregroundStyle(p.greenInk).accessibilityHidden(true)
            }
        case .missing:
            Text("Not installed").font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier(id)
        case .skipped:
            Text("Skipped").font(.castle(.caption)).foregroundStyle(p.text3).accessibilityIdentifier(id)
        case .waiting:
            HStack(spacing: CastleSpace.xs) {
                Text("Waiting").font(.castle(.caption)).foregroundStyle(p.text3).accessibilityIdentifier(id)
                Circle().strokeBorder(p.text3, lineWidth: 1.5).frame(width: 14, height: 14).accessibilityHidden(true)
            }
        case .installing:
            HStack(spacing: CastleSpace.xs) {
                Text("Installing…").font(.castle(.caption, .semibold)).foregroundStyle(p.text).accessibilityIdentifier(id)
                ToolChecklistSpinner().accessibilityHidden(true)
            }
        case .failed:
            HStack(spacing: CastleSpace.xs) {
                Text("Failed").font(.castle(.caption, .semibold)).foregroundStyle(p.redInk).accessibilityIdentifier(id)
                Image(systemName: "xmark.circle.fill").foregroundStyle(p.red).accessibilityHidden(true)
            }
        }
    }

    /// Under the row: the found version and path (quiet), Homebrew's last line, what failed, Krunkit's engine choice.
    private func underLine(_ row: ToolChecklistModel.Row) -> AnyView? {
        let prefix = "\(idPrefix)-tool-\(row.id)"
        switch row.state {
        case let .installed(found):
            guard let found else { return nil }
            return AnyView(Text(found).font(.castle(.caption)).foregroundStyle(p.text3).lineLimit(1).truncationMode(.middle)
                .textSelection(.enabled).accessibilityIdentifier("\(prefix)-found"))
        case let .installing(line):
            return AnyView(Text(line.map { "Homebrew: \($0)" } ?? "Homebrew: starting…").font(.system(size: CastleScale.caption, design: .monospaced))
                .foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail).accessibilityIdentifier("\(prefix)-line"))
        case let .failed(words):
            return AnyView(VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text("Couldn't install \(row.title): \(words).").font(.castle(.caption)).foregroundStyle(p.redInk)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled).accessibilityIdentifier("\(prefix)-error")
                if row.engineChoice { engineChoice(skipped: false) }
            })
        case .missing:
            return row.engineChoice && !model.installing ? AnyView(engineChoice(skipped: false)) : nil
        case .skipped:
            return AnyView(engineChoice(skipped: true))
        case .waiting:
            return nil
        }
    }

    /// D-039's engine explanation, one click from Apple Virtualization: the (i) with what Krunkit gives and costs, and the choice.
    private func engineChoice(skipped: Bool) -> some View {
        let prefix = "\(idPrefix)-tool-krunkit"
        return HStack(spacing: CastleSpace.m) {
            if skipped {
                Text(model.engine.skipped).font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier("\(prefix)-skipped")
                link(model.engine.useKrunkit, id: "\(prefix)-use-krunkit", action: actions.useKrunkit)
            } else {
                link(model.engine.useVZ, id: "\(prefix)-use-vz", action: actions.useVZ)
            }
            Button { infoShown.toggle() } label: { Image(systemName: "info.circle").font(.system(size: 12)).foregroundStyle(p.text2) }
                .buttonStyle(.plain).accessibilityLabel("About the Krunkit engine").accessibilityIdentifier("\(prefix)-info")
                .popover(isPresented: $infoShown, arrowEdge: .bottom) {
                    VStack(alignment: .leading, spacing: CastleSpace.s) {
                        Text(model.engine.detailsTitle).font(.castle(.body, .semibold)).foregroundStyle(p.text)
                        ForEach(model.engine.details, id: \.self) { Text($0).font(.castle(.caption)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true) }
                    }
                    .padding(CastleSpace.m).frame(width: 300, alignment: .leading)
                    .accessibilityElement(children: .combine).accessibilityIdentifier("\(prefix)-popover")
                }
        }
    }

    // MARK: Buttons

    private var buttons: some View {
        HStack(spacing: CastleSpace.m) {
            if model.installing {
                Button("Cancel", action: actions.cancel).buttonStyle(.castle(.secondary, size: .big))
                    .accessibilityIdentifier("\(idPrefix)-tools-cancel")
            } else {
                Button(model.checking ? "Checking…" : "Check Again", action: actions.checkAgain).buttonStyle(.castle(.secondary, size: .big))
                    .disabled(model.checking).accessibilityIdentifier("\(idPrefix)-tools-check")
                if let title = model.installTitle {
                    Button(title, action: actions.install)
                        .buttonStyle(.castle(.primary, size: .big)).keyboardShortcut(.defaultAction)
                        .accessibilityIdentifier("\(idPrefix)-tools-install")
                }
            }
        }
    }

    /// No Homebrew: one line, Homebrew's own install command and the `brew install …` line, both selectable with Copy, and Check Again.
    private func noBrewView(_ noBrew: ToolChecklistModel.NoBrew) -> some View {
        VStack(spacing: CastleSpace.m) {
            Text(noBrew.sentence).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-tools-no-brew")
            VStack(alignment: .leading, spacing: CastleSpace.s) {
                command(noBrew.brewCommand, id: "brew")
                command(noBrew.installCommand, id: "install")
            }
            .frame(maxWidth: 520)
            Button(model.checking ? "Checking…" : "Check Again", action: actions.checkAgain).buttonStyle(.castle(.primary, size: .big))
                .keyboardShortcut(.defaultAction).disabled(model.checking).accessibilityIdentifier("\(idPrefix)-tools-check")
        }
    }

    private func command(_ text: String, id: String) -> some View {
        HStack(spacing: CastleSpace.s) {
            Text(text).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                .lineLimit(2).frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("\(idPrefix)-tools-\(id)-command")
            Button(model.copiedCommand == text ? "Copied" : "Copy") { actions.copy(text) }
                .buttonStyle(.castle(.secondary, size: .small)).fixedSize().accessibilityIdentifier("\(idPrefix)-tools-copy-\(id)")
        }
        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s).background { CardBackground() }
    }

    // MARK: Output

    private var output: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Button(action: actions.toggleOutput) {
                HStack(spacing: CastleSpace.xs) {
                    Image(systemName: model.showsOutput ? "chevron.down" : "chevron.right").font(.system(size: 10, weight: .semibold))
                    Text(model.showsOutput ? "Hide Output" : "Show Output").font(.castle(.caption))
                }
                .foregroundStyle(p.link)
            }
            .buttonStyle(.plain).accessibilityIdentifier("\(idPrefix)-tools-output-toggle")
            if model.showsOutput {
                let text = Text(model.log.joined(separator: "\n")).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text)
                    .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(CastleSpace.s)
                    .accessibilityIdentifier("\(idPrefix)-tools-output")
                Group {
                    if isStatic {
                        text.frame(maxHeight: .infinity, alignment: .bottom).clipped()
                    } else {
                        ScrollView { text }.defaultScrollAnchor(.bottom)
                    }
                }
                .frame(height: 120).background { CardBackground() }
            }
        }
        .frame(maxWidth: 520, alignment: .leading)
    }

    private func link(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize().accessibilityIdentifier(id)
    }
}

/// Centred in the page like the checklist; scrolls when the window is too short (the output open at 1040x680).
/// An offscreen render (the sheet) draws no scroll view: the content centred as is.
private struct ToolChecklistCenteredScroll: ViewModifier {
    @Environment(\.isStaticRender) private var isStatic
    func body(content: Content) -> some View {
        if isStatic {
            content.frame(maxHeight: .infinity)
        } else {
            GeometryReader { geo in
                ScrollView(.vertical) {
                    content.frame(minHeight: geo.size.height)
                }
                .scrollBounceBehavior(.basedOnSize)
            }
        }
    }
}

/// A small spinner (an arc in a static render).
private struct ToolChecklistSpinner: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    var body: some View {
        if isStatic {
            Circle().trim(from: 0, to: 0.7).stroke(p.accent, style: StrokeStyle(lineWidth: 2, lineCap: .round)).rotationEffect(.degrees(-90))
                .frame(width: 13, height: 13)
        } else {
            ProgressView().controlSize(.small).scaleEffect(0.7).frame(width: 14, height: 14)
        }
    }
}
