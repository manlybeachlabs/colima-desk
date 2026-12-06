import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// "What Colima Desk needs" (D-040, T14): the same title, lead, card, type and spacing as first run's checklist. One row per tool (installed:
/// version and path, quiet; missing; while installing: its state and Homebrew's last line), Install with Homebrew (only when pressed),
/// Show Output, Cancel; without Homebrew the commands to copy and Check Again.
/// AX ids: `first-run-tools`, `first-run-tool-<tool>` (value: its state), `first-run-tool-<tool>-state`, `-line`, `-error`, `-use-vz`,
/// `-use-krunkit`, `-info`; `first-run-tools-install`, `-check`, `-cancel`, `-output-toggle`, `-output`, `-no-brew`, `-brew-command`,
/// `-install-command`, `-copy-brew`, `-copy-install`.
struct FirstRunToolsView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<FirstRunFeature>
    @State private var infoShown = false
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        let state = store.state
        let tools = state.toolReport.tools
        VStack(spacing: CastleSpace.l) {
            VStack(spacing: CastleSpace.xs) {
                Text(ToolWords.title).font(.castle(.largeTitle, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("first-run-tools-title")
                Text(ToolWords.lead)
                    .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 520).accessibilityIdentifier("first-run-tools-lead")
            }
            RowsCard {
                ForEach(Array(tools.enumerated()), id: \.element) { index, tool in
                    row(tool, divider: index > 0)
                }
            }
            .frame(maxWidth: 520)
            if state.toolReport.brewPath == nil && !state.toolsToInstall.isEmpty {
                noBrew
            } else {
                buttons
            }
            if let install = state.toolInstall, !install.log.isEmpty { output(install) }
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity)
        .modifier(CenteredScroll())
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("first-run-tools")
    }

    // MARK: Rows

    @ViewBuilder
    private func row(_ tool: DeskTool, divider: Bool) -> some View {
        let rowState = store.state.toolRow(tool)
        VStack(alignment: .leading, spacing: 0) {
            FormControlRow(tool.isOptional ? "\(tool.title) · \(ToolWords.optional)" : tool.title, help: tool.why, divider: divider) {
                trailing(tool, rowState)
            }
            if let under = underLine(tool, rowState) {
                under
                    .padding(.horizontal, CastleSpace.groupPadding).padding(.bottom, CastleSpace.s).padding(.top, -CastleSpace.xs)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tool.title)
        .accessibilityValue(Self.value(rowState))
        .accessibilityIdentifier("first-run-tool-\(tool.rawValue)")
    }

    /// The row's state in one word (its accessibility value).
    static func value(_ state: ToolRowState) -> String {
        switch state {
        case .installed: "installed"
        case .missing: "missing"
        case .skipped: "skipped"
        case .waiting: "waiting"
        case .installing: "installing"
        case .failed: "failed"
        }
    }

    @ViewBuilder
    private func trailing(_ tool: DeskTool, _ state: ToolRowState) -> some View {
        let id = "first-run-tool-\(tool.rawValue)-state"
        switch state {
        case .installed:
            HStack(spacing: CastleSpace.xs) {
                Text("Installed").font(.castle(.caption)).foregroundStyle(p.text2)
                Image(systemName: "checkmark.circle.fill").foregroundStyle(p.greenInk)
            }
            .accessibilityElement(children: .combine).accessibilityIdentifier(id)
        case .missing:
            Text("Not installed").font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier(id)
        case .skipped:
            Text("Skipped").font(.castle(.caption)).foregroundStyle(p.text3).accessibilityIdentifier(id)
        case .waiting:
            HStack(spacing: CastleSpace.xs) {
                Text("Waiting").font(.castle(.caption)).foregroundStyle(p.text3)
                Circle().strokeBorder(p.text3, lineWidth: 1.5).frame(width: 14, height: 14)
            }
            .accessibilityElement(children: .combine).accessibilityIdentifier(id)
        case .installing:
            HStack(spacing: CastleSpace.xs) {
                Text("Installing…").font(.castle(.caption, .semibold)).foregroundStyle(p.text)
                Spinner()
            }
            .accessibilityElement(children: .combine).accessibilityIdentifier(id)
        case .failed:
            HStack(spacing: CastleSpace.xs) {
                Text("Failed").font(.castle(.caption, .semibold)).foregroundStyle(p.redInk)
                Image(systemName: "xmark.circle.fill").foregroundStyle(p.red)
            }
            .accessibilityElement(children: .combine).accessibilityIdentifier(id)
        }
    }

    /// Under the row: the found version and path (quiet), Homebrew's last line, what failed, Krunkit's engine choice.
    private func underLine(_ tool: DeskTool, _ state: ToolRowState) -> AnyView? {
        let prefix = "first-run-tool-\(tool.rawValue)"
        switch state {
        case let .installed(found):
            guard let found else { return nil }
            return AnyView(Text(ToolWords.foundLine(found)).font(.castle(.caption)).foregroundStyle(p.text3).lineLimit(1).truncationMode(.middle)
                .textSelection(.enabled).accessibilityIdentifier("\(prefix)-found"))
        case let .installing(line):
            return AnyView(Text(line.map { "Homebrew: \($0)" } ?? "Homebrew: starting…").font(.system(size: CastleScale.caption, design: .monospaced))
                .foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail).accessibilityIdentifier("\(prefix)-line"))
        case let .failed(words):
            return AnyView(VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text("Couldn't install \(tool.title): \(words).").font(.castle(.caption)).foregroundStyle(p.redInk)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled).accessibilityIdentifier("\(prefix)-error")
                if tool == .krunkit { krunkitChoice(skipped: false) }
            })
        case .missing:
            return tool == .krunkit && !store.state.isInstallingTools ? AnyView(krunkitChoice(skipped: false)) : nil
        case .skipped:
            return AnyView(krunkitChoice(skipped: true))
        case .waiting:
            return nil
        }
    }

    /// D-039's engine explanation, one click from Apple Virtualization: the (i) with what Krunkit gives and costs, and the choice.
    private func krunkitChoice(skipped: Bool) -> some View {
        HStack(spacing: CastleSpace.m) {
            if skipped {
                Text(ToolWords.skipped).font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier("first-run-tool-krunkit-skipped")
                link(EngineWords.useKrunkit, id: "first-run-tool-krunkit-use-krunkit") { store.send(.toolsUseKrunkitTapped) }
            } else {
                link(EngineWords.useVZ, id: "first-run-tool-krunkit-use-vz") { store.send(.toolsUseVZTapped) }
            }
            Button { infoShown.toggle() } label: { Image(systemName: "info.circle").font(.system(size: 12)).foregroundStyle(p.text2) }
                .buttonStyle(.plain).accessibilityLabel("About the Krunkit engine").accessibilityIdentifier("first-run-tool-krunkit-info")
                .popover(isPresented: $infoShown, arrowEdge: .bottom) {
                    VStack(alignment: .leading, spacing: CastleSpace.s) {
                        Text("Lightweight engine (Krunkit)").font(.castle(.body, .semibold)).foregroundStyle(p.text)
                        ForEach(EngineWords.krunkitDetails, id: \.self) { Text($0).font(.castle(.caption)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true) }
                    }
                    .padding(CastleSpace.m).frame(width: 300, alignment: .leading)
                    .accessibilityElement(children: .combine).accessibilityIdentifier("first-run-tool-krunkit-popover")
                }
        }
    }

    // MARK: Buttons

    private var buttons: some View {
        let state = store.state
        return HStack(spacing: CastleSpace.m) {
            if state.isInstallingTools {
                Button("Cancel") { store.send(.toolsCancelTapped) }.buttonStyle(.castle(.secondary, size: .big))
                    .accessibilityIdentifier("first-run-tools-cancel")
            } else {
                Button(state.isChecking ? "Checking…" : "Check Again") { store.send(.checkAgain) }.buttonStyle(.castle(.secondary, size: .big))
                    .disabled(state.isChecking).accessibilityIdentifier("first-run-tools-check")
                if state.canInstallTools {
                    Button(state.toolsFailed ? "Try Again" : ToolWords.install) { store.send(.toolsInstallTapped) }
                        .buttonStyle(.castle(.primary, size: .big)).keyboardShortcut(.defaultAction)
                        .accessibilityIdentifier("first-run-tools-install")
                }
            }
        }
    }

    /// No Homebrew: one line, Homebrew's own install command and the `brew install …` line, both selectable with Copy, and Check Again.
    private var noBrew: some View {
        let state = store.state
        let install = ToolWords.brewInstallCommand(state.toolsToInstall)
        return VStack(spacing: CastleSpace.m) {
            Text(ToolWords.noBrew).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("first-run-tools-no-brew")
            VStack(alignment: .leading, spacing: CastleSpace.s) {
                command(ToolWords.homebrewInstallCommand, id: "brew")
                command(install, id: "install")
            }
            .frame(maxWidth: 520)
            Button(state.isChecking ? "Checking…" : "Check Again") { store.send(.checkAgain) }.buttonStyle(.castle(.primary, size: .big))
                .keyboardShortcut(.defaultAction).disabled(state.isChecking).accessibilityIdentifier("first-run-tools-check")
        }
    }

    private func command(_ text: String, id: String) -> some View {
        HStack(spacing: CastleSpace.s) {
            Text(text).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled)
                .lineLimit(2).frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("first-run-tools-\(id)-command")
            Button(store.copiedCommand == text ? "Copied" : "Copy") { store.send(.copyCommandTapped(text)) }
                .buttonStyle(.castle(.secondary, size: .small)).fixedSize().accessibilityIdentifier("first-run-tools-copy-\(id)")
        }
        .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s).background { CardBackground() }
    }

    // MARK: Output

    private func output(_ install: ToolInstall) -> some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Button { store.send(.toolsOutputToggled) } label: {
                HStack(spacing: CastleSpace.xs) {
                    Image(systemName: store.showsToolOutput ? "chevron.down" : "chevron.right").font(.system(size: 10, weight: .semibold))
                    Text(store.showsToolOutput ? "Hide Output" : "Show Output").font(.castle(.caption))
                }
                .foregroundStyle(p.link)
            }
            .buttonStyle(.plain).accessibilityIdentifier("first-run-tools-output-toggle")
            if store.showsToolOutput {
                let text = Text(install.log.joined(separator: "\n")).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text)
                    .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(CastleSpace.s)
                    .accessibilityIdentifier("first-run-tools-output")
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
private struct CenteredScroll: ViewModifier {
    @Environment(\.isStaticRender) private var isStatic
    func body(content: Content) -> some View {
        if isStatic {
            content.frame(maxHeight: .infinity)
        } else {
            scrolling(content)
        }
    }

    private func scrolling(_ content: Content) -> some View {
        GeometryReader { geo in
            ScrollView(.vertical) {
                content.frame(minHeight: geo.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
    }
}

/// A small spinner (an arc in a static render).
private struct Spinner: View {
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
