import SwiftUI

/// Why a Docker or Kubernetes page has nothing to show: the one calm state every page uses (T12).
public enum EngineOffKind: Equatable, Hashable, Sendable {
    case noColima
    case noMachine
    case stopped(machine: String, otherRunning: String?)
    /// The machine starts: the step words ("Starting Docker…") and the time so far ("0:12").
    case starting(machine: String, step: String?, elapsed: String?)
    case creating(machine: String, step: String?, elapsed: String?)
    /// The machine restarts for a reason the page names in one calm line ("default is restarting to turn on Kubernetes") with its step
    /// ("Downloading Kubernetes · 42 of about 240 MB") and the time; the Machines page has the steps in full (T3).
    /// `note`: one sentence under the step line, e.g. whose download it is (owner 2.2: Colima downloads Kubernetes, the app shows it).
    case restarting(machine: String, headline: String, step: String?, elapsed: String?, note: String? = nil)
    /// The start failed with Colima's message in plain words.
    case failed(machine: String, message: String)

    /// Starting or creating: no buttons, same layout.
    public var isBusy: Bool {
        switch self {
        case .starting, .creating, .restarting: true
        default: false
        }
    }
}

/// The words of the engine-off state, built here so every page says the same thing (synthesis §5).
public enum EngineOffWords {
    public static func title(_ kind: EngineOffKind) -> String {
        switch kind {
        case .noColima: Sentences.notInstalledTitle
        case .noMachine: "No Colima machine yet"
        case let .stopped(machine, _): "\(machine) is stopped"
        case let .starting(machine, _, _): ProgressWord.busy(.starting, machine)
        case let .creating(machine, _, _): ProgressWord.busy(.creating, machine)
        case let .restarting(_, headline, _, _, _): headline
        case let .failed(machine, _): "\(machine) didn't start"
        }
    }

    /// The sentence under the title; `noun` is what the page lists ("containers", "images", "activity").
    public static func line(_ kind: EngineOffKind, noun: String) -> String {
        switch kind {
        case .noColima: Sentences.notInstalledLine
        case .noMachine: "Docker runs inside a Colima machine. Create the default one to start using docker."
        case .stopped where noun == "pods" || noun == "services":
            "Kubernetes runs inside this machine and is turned on for each machine. Start it to see your \(noun)."
        case .stopped: "Docker runs inside this machine. Start it to see your \(noun)."
        case let .starting(_, step, elapsed), let .creating(_, step, elapsed), let .restarting(_, _, step, elapsed, _):
            [step, elapsed].compactMap { $0 }.joined(separator: " ")
        case let .failed(_, message): Sentences.ended(message)
        }
    }

    /// The extra line when another machine runs: "work is running."
    public static func otherLine(_ kind: EngineOffKind) -> String? {
        if case let .stopped(_, other?) = kind { return "\(other) is running." }
        return nil
    }

    /// The main button, if any.
    public static func primary(_ kind: EngineOffKind) -> String? {
        switch kind {
        case .noColima: Sentences.checkAgain
        case .noMachine: "Create Default Machine"
        case let .stopped(machine, _): "Start \(machine)"
        case .starting, .creating, .restarting: nil
        case .failed: "Try Again"
        }
    }
}

/// The page-wide state when the picked machine's Docker is not on: an icon tile, a title, one line, one main button and a link, centred in the
/// page (never in the list column). Starting and creating keep the same layout with the step line and no buttons, so nothing jumps or flashes.
/// AX ids: `<idPrefix>-engine-off` (or `<idPrefix>-engine-starting` while starting or creating), `-engine-off-title`, `-engine-off-line`,
/// `-engine-off-start`, `-engine-off-create`, `-engine-off-customize`, `-engine-off-machines`, `-engine-off-show-other`, `-engine-off-check`,
/// `-engine-off-copy`.
public struct EngineOffView: View {
    @Environment(\.palette) private var p
    /// The shell's blocks (EV2-05, EV2-06): the engine block and the tool list of the Machines page.
    @Environment(\.engineOffExtras) private var extras
    let kind: EngineOffKind
    let noun: String
    let idPrefix: String
    let onStart: () -> Void
    let onCreateDefault: () -> Void
    let onCustomize: () -> Void
    let onOpenMachines: () -> Void
    let onShowOther: () -> Void
    let onCheckAgain: () -> Void
    let caption: String?

    /// - Parameters:
    ///   - caption: under Create Default Machine (no machine): the recommended settings ("2 CPUs · 4 GB memory · …").
    public init(kind: EngineOffKind, noun: String, idPrefix: String, caption: String? = nil, onStart: @escaping () -> Void = {}, onCreateDefault: @escaping () -> Void = {},
                onCustomize: @escaping () -> Void = {}, onOpenMachines: @escaping () -> Void = {}, onShowOther: @escaping () -> Void = {},
                onCheckAgain: @escaping () -> Void = {}) {
        self.kind = kind
        self.noun = noun
        self.idPrefix = idPrefix
        self.caption = caption
        self.onStart = onStart
        self.onCreateDefault = onCreateDefault
        self.onCustomize = onCustomize
        self.onOpenMachines = onOpenMachines
        self.onShowOther = onShowOther
        self.onCheckAgain = onCheckAgain
    }

    /// The side of the icon tile.
    public static var tileSide: CGFloat { 44 }

    private var rootID: String { kind.isBusy ? "\(idPrefix)-engine-starting" : "\(idPrefix)-engine-off" }

    public var body: some View {
        if case .noColima = kind, let toolList = extras.toolList {
            // Not installed: the tool list with Install with Homebrew, the same as Machines and Commands (EV2-06).
            toolList(idPrefix)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(p.page)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier(rootID)
        } else {
            state
        }
    }

    private var shownCaption: String? { extras.caption ?? caption }

    private var state: some View {
        VStack(spacing: CastleSpace.m) {
            tile
            Text(EngineOffWords.title(kind)).font(.castle(.callout, .semibold)).foregroundStyle(p.text).multilineTextAlignment(.center)
                .accessibilityAddTraits(.isHeader).accessibilityIdentifier("\(idPrefix)-engine-off-title")
            lineView
            if let other = EngineOffWords.otherLine(kind) {
                HStack(spacing: CastleSpace.xs) {
                    Text(other).font(.castle(.body)).foregroundStyle(p.text2)
                    Button("Show \(otherName ?? "")", action: onShowOther).buttonStyle(.castle(.plain, size: .small)).fixedSize()
                        .accessibilityIdentifier("\(idPrefix)-engine-off-show-other")
                }
            }
            buttons.frame(minHeight: CastleSpace.primaryHeight).padding(.top, CastleSpace.xs)
            if case .noMachine = kind {
                // The Machines empty page's block (EV2-05): the caption with sizes, engine and time, why Create is off, the engine block.
                if let caption = shownCaption {
                    Text(caption).font(.castle(.caption)).foregroundStyle(p.text2).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-engine-off-caption")
                }
                if let reason = extras.createBlockedReason {
                    Text(reason).font(.castle(.caption)).foregroundStyle(p.text).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-engine-off-create-reason")
                }
                if let engineBlock = extras.engineBlock { engineBlock("\(idPrefix)-engine-off-engine") }
            }
        }
        .frame(maxWidth: 480)
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(rootID)
    }

    private var otherName: String? {
        if case let .stopped(_, other) = kind { return other }
        return nil
    }

    private var tile: some View {
        let symbol = kind == .noColima ? "shippingbox" : "power"
        let busy = kind.isBusy
        return Image(systemName: symbol).font(.system(size: 20, weight: .medium)).foregroundStyle(busy ? p.accent : p.text2)
            .frame(width: Self.tileSide, height: Self.tileSide)
            .background(RoundedRectangle(cornerRadius: CastleRadius.tile(Self.tileSide) + 1, style: .continuous).fill(busy ? p.accentSoft : p.fill))
            .accessibilityHidden(true)
    }

    @ViewBuilder private var lineView: some View {
        switch kind {
        case let .restarting(_, _, step, elapsed, note):
            VStack(spacing: CastleSpace.xs) {
                TickingStepLine(text: step ?? "", elapsed: elapsed, id: "\(idPrefix)-engine-step")
                    .opacity(step == nil && elapsed == nil ? 0 : 1)
                if let note {
                    Text(note).font(.castle(.caption)).foregroundStyle(p.text3).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-engine-note")
                }
            }
        case let .starting(_, step, elapsed), let .creating(_, step, elapsed):
            TickingStepLine(text: step ?? "", elapsed: elapsed, id: "\(idPrefix)-engine-step")
                .opacity(step == nil && elapsed == nil ? 0 : 1)
        case .noColima:
            VStack(spacing: CastleSpace.s) {
                Text(EngineOffWords.line(kind, noun: noun)).font(.castle(.body)).foregroundStyle(p.text2)
                    .accessibilityIdentifier("\(idPrefix)-engine-off-line")
                HStack(spacing: CastleSpace.s) {
                    Text(Sentences.notInstalledCommand).font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                    CopyButton("Copy", symbol: "doc.on.doc", id: "\(idPrefix)-engine-off-copy") { Pasteboard.copy(Sentences.notInstalledCommand) }
                }
                .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.xs).background { CardBackground(radius: CastleRadius.control) }
            }
        default:
            Text(EngineOffWords.line(kind, noun: noun)).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-engine-off-line")
        }
    }

    @ViewBuilder private var buttons: some View {
        switch kind {
        case .noColima:
            Button(Sentences.checkAgain, action: onCheckAgain).buttonStyle(.castle(.primary, size: .big)).fixedSize()
                .accessibilityIdentifier("\(idPrefix)-engine-off-check")
        case .noMachine:
            // The one order of the create block (Machines empty, first run, every Docker page): Customize… then the primary
            // Create Default Machine on the trailing side, as macOS puts the default button (EV3-03).
            HStack(spacing: CastleSpace.s) {
                Button("Customize…", action: onCustomize).buttonStyle(.castle(.secondary, size: .big)).fixedSize()
                    .accessibilityIdentifier("\(idPrefix)-engine-off-customize")
                Button("Create Default Machine", action: onCreateDefault).buttonStyle(.castle(.primary, size: .big)).fixedSize()
                    .disabled(extras.createBlockedReason != nil)
                    .help(extras.createBlockedReason ?? "Create the recommended machine")
                    .accessibilityIdentifier("\(idPrefix)-engine-off-create")
            }
        case let .stopped(machine, _):
            HStack(spacing: CastleSpace.m) {
                Button("Start \(machine)", action: onStart).buttonStyle(.castle(.primary, size: .big)).fixedSize()
                    .accessibilityIdentifier("\(idPrefix)-engine-off-start")
                machinesLink
            }
        case .failed:
            HStack(spacing: CastleSpace.m) {
                Button("Try Again", action: onStart).buttonStyle(.castle(.primary, size: .big)).fixedSize()
                    .accessibilityIdentifier("\(idPrefix)-engine-off-start")
                machinesLink
            }
        case .starting, .creating, .restarting:
            Color.clear.frame(width: 1, height: CastleSpace.primaryHeight).accessibilityHidden(true)
        }
    }

    private var machinesLink: some View {
        Button("Machines…", action: onOpenMachines).buttonStyle(.castle(.plain)).fixedSize()
            .accessibilityIdentifier("\(idPrefix)-engine-off-machines")
    }
}
