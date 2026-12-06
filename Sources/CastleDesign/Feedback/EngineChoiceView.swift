import SwiftUI

/// The engine block before a create, in plain values (CastleDesign does not know DeskKit's engine): the line with an (i), the one-click
/// links ("Use Apple Virtualization instead", "Use Krunkit instead"), Install Krunkit with its steps, the command to copy without Homebrew,
/// Check Again. The empty Machines page, the New Machine sheet and every Docker page's no-machine state draw it (EV2-05: one view).
public struct EngineChoiceModel: Equatable {
    /// Install Krunkit's run: Homebrew's lines, then done or the failure.
    public struct Install: Equatable {
        public var lines: [String]
        public var running: Bool
        public var error: String?
        public init(lines: [String] = [], running: Bool = true, error: String? = nil) { self.lines = lines; self.running = running; self.error = error }
    }

    /// The words, from DeskKit's `EngineWords`.
    public struct Words: Equatable {
        public var useVZ: String
        public var useKrunkit: String
        public var installKrunkit: String
        public var detailsTitle: String
        public var details: [String]
        public init(useVZ: String, useKrunkit: String, installKrunkit: String, detailsTitle: String, details: [String]) {
            self.useVZ = useVZ; self.useKrunkit = useKrunkit; self.installKrunkit = installKrunkit; self.detailsTitle = detailsTitle; self.details = details
        }
    }

    /// nil while the Mac was not read: nothing shows.
    public var line: String?
    /// Create waits (Krunkit chosen but not installed): a warning mark before the line.
    public var blocked: Bool
    public var showsInfo: Bool
    public var infoShown: Bool
    public var showsUseVZ: Bool
    public var showsUseKrunkit: Bool
    public var showsInstall: Bool
    public var showsCopyCommand: Bool
    public var showsCheckAgain: Bool
    public var installCommand: String
    public var copied: Bool
    public var install: Install?
    public var words: Words

    public init(line: String?, blocked: Bool = false, showsInfo: Bool = false, infoShown: Bool = false, showsUseVZ: Bool = false, showsUseKrunkit: Bool = false,
                showsInstall: Bool = false, showsCopyCommand: Bool = false, showsCheckAgain: Bool = false, installCommand: String = "", copied: Bool = false,
                install: Install? = nil, words: Words) {
        self.line = line; self.blocked = blocked; self.showsInfo = showsInfo; self.infoShown = infoShown; self.showsUseVZ = showsUseVZ
        self.showsUseKrunkit = showsUseKrunkit; self.showsInstall = showsInstall; self.showsCopyCommand = showsCopyCommand
        self.showsCheckAgain = showsCheckAgain; self.installCommand = installCommand; self.copied = copied; self.install = install; self.words = words
    }

    /// Download until Homebrew pours, then Install; done when brew ends well, the running one failed when it does not.
    public static func installRows(_ install: Install) -> [StepRow] {
        let pouring = install.lines.contains { $0.contains("Pouring") || $0.contains("Installing") || $0.contains("🍺") }
        let failed = install.error != nil
        let download: StepRow.Status = pouring || (!install.running && !failed) ? .done : (failed ? .failed : .running)
        let place: StepRow.Status = !install.running && !failed ? .done : (pouring ? (failed ? .failed : .running) : .waiting)
        return [StepRow(title: "Download Krunkit", status: download), StepRow(title: "Install Krunkit", status: place)]
    }
}

/// The buttons of the engine block.
public struct EngineChoiceActions {
    public var info: () -> Void
    public var infoDismissed: () -> Void
    public var useVZ: () -> Void
    public var useKrunkit: () -> Void
    public var install: () -> Void
    public var copyCommand: () -> Void
    public var checkAgain: () -> Void
    public init(info: @escaping () -> Void = {}, infoDismissed: @escaping () -> Void = {}, useVZ: @escaping () -> Void = {}, useKrunkit: @escaping () -> Void = {},
                install: @escaping () -> Void = {}, copyCommand: @escaping () -> Void = {}, checkAgain: @escaping () -> Void = {}) {
        self.info = info; self.infoDismissed = infoDismissed; self.useVZ = useVZ; self.useKrunkit = useKrunkit; self.install = install
        self.copyCommand = copyCommand; self.checkAgain = checkAgain
    }
}

/// The engine block (D-039): one line under the caption with an (i) that opens a small popover, and the one-click links; Install Krunkit with
/// its output in the step view style. Ids: `<idPrefix>` (the block), `-line`, `-info`, `-popover`, `-install`, `-command`, `-copy`, `-use-vz`,
/// `-use-krunkit`, `-check-again`, `-install-output`.
public struct EngineChoiceView: View {
    let model: EngineChoiceModel
    let idPrefix: String
    let actions: EngineChoiceActions
    let alignment: HorizontalAlignment
    /// The sheet's form: the Engine row already says why Krunkit is off and has the choices, so only Install Krunkit and its steps show.
    let inForm: Bool
    @Environment(\.palette) private var p

    public init(_ model: EngineChoiceModel, idPrefix: String, actions: EngineChoiceActions, alignment: HorizontalAlignment = .center, inForm: Bool = false) {
        self.model = model
        self.idPrefix = idPrefix
        self.actions = actions
        self.alignment = alignment
        self.inForm = inForm
    }

    public var body: some View {
        VStack(alignment: alignment, spacing: CastleSpace.xs) {
            if let line = model.line {
                if !inForm {
                    HStack(spacing: CastleSpace.xs) {
                        if model.blocked, model.install?.running != true {
                            Image(systemName: "exclamationmark.triangle.fill").font(.system(size: 11)).foregroundStyle(p.orangeInk).accessibilityHidden(true)
                        }
                        Text(line).font(.castle(.caption)).foregroundStyle(model.blocked ? p.text : p.text2)
                            .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-line")
                        if model.showsInfo { infoButton }
                    }
                }
                links
            }
            if let install = model.install { installProgress(install) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(idPrefix)
    }

    private var infoButton: some View {
        Button(action: actions.info) {
            Image(systemName: "info.circle").font(.system(size: 12)).foregroundStyle(p.text2)
        }
        .buttonStyle(.plain).help("About the Krunkit engine")
        .accessibilityLabel("About the Krunkit engine").accessibilityIdentifier("\(idPrefix)-info")
        .popover(isPresented: Binding(get: { model.infoShown }, set: { if !$0 { actions.infoDismissed() } }), arrowEdge: .bottom) {
            EngineChoicePopover(words: model.words, idPrefix: idPrefix)
        }
    }

    @ViewBuilder
    private var links: some View {
        if model.showsInstall || (model.showsUseVZ && !inForm) || model.showsUseKrunkit || model.showsCopyCommand || model.showsCheckAgain {
            HStack(spacing: CastleSpace.m) {
                if model.showsInstall {
                    Button(model.words.installKrunkit, action: actions.install).buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                        .accessibilityIdentifier("\(idPrefix)-install")
                }
                if model.showsCopyCommand {
                    Text(model.installCommand).font(.castle(.caption).monospaced()).foregroundStyle(p.text).textSelection(.enabled)
                        .accessibilityIdentifier("\(idPrefix)-command")
                    link(model.copied ? "Copied" : "Copy Command", id: "copy", action: actions.copyCommand)
                }
                if model.showsUseVZ, !inForm { link(model.words.useVZ, id: "use-vz", action: actions.useVZ) }
                if model.showsUseKrunkit { link(model.words.useKrunkit, id: "use-krunkit", action: actions.useKrunkit) }
                if model.showsCheckAgain { link("Check Again", id: "check-again", action: actions.checkAgain) }
            }
        }
    }

    private func link(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize()
            .accessibilityIdentifier("\(idPrefix)-\(id)")
    }

    private func installProgress(_ install: EngineChoiceModel.Install) -> some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            StepProgressView(rows: EngineChoiceModel.installRows(install), line: nil, fraction: nil, total: "", idPrefix: "\(idPrefix)-install")
            Text(install.error ?? install.lines.last.map { "Homebrew: \($0)" } ?? "Homebrew: starting…")
                .font(.system(size: CastleScale.caption, design: install.error == nil ? .monospaced : .default))
                .foregroundStyle(install.error == nil ? p.text2 : p.redInk).lineLimit(2).truncationMode(.tail)
                .frame(maxWidth: 420, alignment: .leading).accessibilityIdentifier("\(idPrefix)-install-output")
        }
        .frame(maxWidth: 420, alignment: .leading)
    }
}

/// The (i) popover: what Krunkit gives and what it costs.
struct EngineChoicePopover: View {
    let words: EngineChoiceModel.Words
    let idPrefix: String
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            Text(words.detailsTitle).font(.castle(.body, .semibold)).foregroundStyle(p.text)
            ForEach(Array(words.details.enumerated()), id: \.offset) { index, line in
                HStack(alignment: .firstTextBaseline, spacing: CastleSpace.xs) {
                    Image(systemName: index == 0 ? "checkmark" : "minus").font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(index == 0 ? p.greenInk : p.text2).accessibilityHidden(true)
                    Text(line).font(.castle(.caption)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(CastleSpace.m)
        .frame(width: 300, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("\(idPrefix)-popover")
    }
}

/// What the shell lends every page's engine-off state (EV2-05, EV2-06): the same blocks as the Machines page, built where the engine and
/// tools stores live. Each takes the page's id prefix.
public struct EngineOffExtras {
    /// No machine: the engine block under the caption.
    public var engineBlock: ((String) -> AnyView)?
    /// No machine: the caption with the engine the one-click create uses (overrides the page's own).
    public var caption: String?
    /// No machine: Create Default Machine is off, and this says why (EV2-08).
    public var createBlockedReason: String?
    /// Colima (or the docker command) is not installed: the tool list with Install with Homebrew.
    public var toolList: ((String) -> AnyView)?

    public init(engineBlock: ((String) -> AnyView)? = nil, caption: String? = nil, createBlockedReason: String? = nil, toolList: ((String) -> AnyView)? = nil) {
        self.engineBlock = engineBlock; self.caption = caption; self.createBlockedReason = createBlockedReason; self.toolList = toolList
    }
}

private struct EngineOffExtrasKey: EnvironmentKey { static var defaultValue: EngineOffExtras { EngineOffExtras() } }
extension EnvironmentValues {
    /// The shell's blocks for the engine-off state (`EngineOffExtras`).
    public var engineOffExtras: EngineOffExtras {
        get { self[EngineOffExtrasKey.self] }
        set { self[EngineOffExtrasKey.self] = newValue }
    }
}
