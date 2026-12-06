import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The engine line before a create (D-039): one line under the caption with an (i) that opens a small popover, and the one-click links
/// ("Use Apple Virtualization instead", "Use Krunkit instead"), Install Krunkit with its output in the step view style, the command to copy
/// without Homebrew, Check Again when the Mac lacks something else. Words §5: short, plain.
public struct EngineLineView: View {
    @Bindable var store: StoreOf<DefaultEngineFeature>
    let idPrefix: String
    let alignment: HorizontalAlignment
    /// The sheet's form: the Engine row already says why Krunkit is off and has the choices, so only Install Krunkit and its steps show.
    let inForm: Bool
    @Environment(\.palette) private var p

    public init(store: StoreOf<DefaultEngineFeature>, idPrefix: String, alignment: HorizontalAlignment = .center, inForm: Bool = false) {
        self.inForm = inForm
        self.store = store
        self.idPrefix = idPrefix
        self.alignment = alignment
    }

    public var body: some View {
        VStack(alignment: alignment, spacing: CastleSpace.xs) {
            if let line = store.state.line {
                if !inForm {
                HStack(spacing: CastleSpace.xs) {
                    if store.state.blocked, store.install?.running != true {
                        Image(systemName: "exclamationmark.triangle.fill").font(.system(size: 11)).foregroundStyle(p.orangeInk).accessibilityHidden(true)
                    }
                    Text(line).font(.castle(.caption)).foregroundStyle(store.state.blocked ? p.text : p.text2)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("\(idPrefix)-line")
                    if store.state.showsInfo { infoButton }
                }
                }
                links
            }
            if let install = store.install { installProgress(install) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(idPrefix)
    }

    private var infoButton: some View {
        Button { store.send(.infoTapped) } label: {
            Image(systemName: "info.circle").font(.system(size: 12)).foregroundStyle(p.text2)
        }
        .buttonStyle(.plain).help("About the Krunkit engine")
        .accessibilityLabel("About the Krunkit engine").accessibilityIdentifier("\(idPrefix)-info")
        .popover(isPresented: Binding(get: { store.infoShown }, set: { if !$0 { store.send(.infoDismissed) } }), arrowEdge: .bottom) {
            EngineInfoPopover(idPrefix: idPrefix)
        }
    }

    @ViewBuilder
    private var links: some View {
        let state = store.state
        if state.showsInstall || (state.showsUseVZ && !inForm) || state.showsUseKrunkit || state.showsCopyCommand || state.showsCheckAgain {
            HStack(spacing: CastleSpace.m) {
                if state.showsInstall {
                    Button(EngineWords.installKrunkit) { store.send(.installTapped) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                        .accessibilityIdentifier("\(idPrefix)-install")
                }
                if state.showsCopyCommand {
                    Text(EngineCapability.installCommand).font(.castle(.caption).monospaced()).foregroundStyle(p.text).textSelection(.enabled)
                        .accessibilityIdentifier("\(idPrefix)-command")
                    link(store.copied ? "Copied" : "Copy Command", id: "copy") { store.send(.copyCommandTapped) }
                }
                if state.showsUseVZ, !inForm { link(EngineWords.useVZ, id: "use-vz") { store.send(.useVZTapped) } }
                if state.showsUseKrunkit { link(EngineWords.useKrunkit, id: "use-krunkit") { store.send(.useKrunkitTapped) } }
                if state.showsCheckAgain { link("Check Again", id: "check-again") { store.send(.checkAgainTapped) } }
            }
        }
    }

    private func link(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize()
            .accessibilityIdentifier("\(idPrefix)-\(id)")
    }

    /// Install Krunkit in the step view style: Download, Install, then brew's latest line.
    private func installProgress(_ install: DefaultEngineFeature.Install) -> some View {
        let rows = Self.installRows(install)
        return VStack(alignment: .leading, spacing: CastleSpace.xs) {
            StepProgressView(rows: rows, line: nil, fraction: nil, total: "", idPrefix: "\(idPrefix)-install")
            Text(install.error ?? install.lines.last.map { "Homebrew: \($0)" } ?? "Homebrew: starting…")
                .font(.system(size: CastleScale.caption, design: install.error == nil ? .monospaced : .default))
                .foregroundStyle(install.error == nil ? p.text2 : p.redInk).lineLimit(2).truncationMode(.tail)
                .frame(maxWidth: 420, alignment: .leading).accessibilityIdentifier("\(idPrefix)-install-output")
        }
        .frame(maxWidth: 420, alignment: .leading)
    }

    /// Download until Homebrew pours, then Install; done when brew ends well, the running one failed when it does not.
    static func installRows(_ install: DefaultEngineFeature.Install) -> [StepRow] {
        let pouring = install.lines.contains { $0.contains("Pouring") || $0.contains("Installing") || $0.contains("🍺") }
        let failed = install.error != nil
        let download: StepRow.Status = pouring || (!install.running && !failed) ? .done : (failed ? .failed : .running)
        let place: StepRow.Status = !install.running && !failed ? .done : (pouring ? (failed ? .failed : .running) : .waiting)
        return [StepRow(title: "Download Krunkit", status: download), StepRow(title: "Install Krunkit", status: place)]
    }
}

/// The (i) popover: what Krunkit gives and what it costs, three short lines.
struct EngineInfoPopover: View {
    let idPrefix: String
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            Text("Lightweight engine (Krunkit)").font(.castle(.body, .semibold)).foregroundStyle(p.text)
            ForEach(Array(EngineWords.krunkitDetails.enumerated()), id: \.offset) { index, line in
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
