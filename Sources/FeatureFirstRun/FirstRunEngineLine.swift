import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// First run's engine line under the create caption (D-039), the same words as the empty Machines page: the line, an (i) with what Krunkit
/// gives and costs, "Use Apple Virtualization instead" / "Use Krunkit instead", Install Krunkit (only when pressed) or the command to copy.
struct FirstRunEngineLine: View {
    @Bindable var store: StoreOf<DefaultEngineFeature>
    @Environment(\.palette) private var p

    var body: some View {
        let state = store.state
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            if let line = state.line {
                HStack(spacing: CastleSpace.xs) {
                    Text(state.install?.error ?? line).font(.castle(.caption)).foregroundStyle(state.blocked ? p.text : p.text2)
                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("first-run-engine-line")
                    if state.showsInfo {
                        Button { store.send(.infoTapped) } label: { Image(systemName: "info.circle").font(.system(size: 12)).foregroundStyle(p.text2) }
                            .buttonStyle(.plain).accessibilityLabel("About the Krunkit engine").accessibilityIdentifier("first-run-engine-info")
                            .popover(isPresented: Binding(get: { store.infoShown }, set: { if !$0 { store.send(.infoDismissed) } }), arrowEdge: .bottom) {
                                VStack(alignment: .leading, spacing: CastleSpace.s) {
                                    Text("Lightweight engine (Krunkit)").font(.castle(.body, .semibold)).foregroundStyle(p.text)
                                    ForEach(EngineWords.krunkitDetails, id: \.self) { Text($0).font(.castle(.caption)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true) }
                                }
                                .padding(CastleSpace.m).frame(width: 300, alignment: .leading)
                                .accessibilityElement(children: .combine).accessibilityIdentifier("first-run-engine-popover")
                            }
                    }
                }
                HStack(spacing: CastleSpace.m) {
                    if state.showsInstall {
                        Button(EngineWords.installKrunkit) { store.send(.installTapped) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                            .accessibilityIdentifier("first-run-engine-install")
                    }
                    if state.showsCopyCommand {
                        Text(EngineCapability.installCommand).font(.castle(.caption).monospaced()).textSelection(.enabled).accessibilityIdentifier("first-run-engine-command")
                        link(store.copied ? "Copied" : "Copy Command", id: "copy") { store.send(.copyCommandTapped) }
                    }
                    if state.showsUseVZ { link(EngineWords.useVZ, id: "use-vz") { store.send(.useVZTapped) } }
                    if state.showsUseKrunkit { link(EngineWords.useKrunkit, id: "use-krunkit") { store.send(.useKrunkitTapped) } }
                }
            }
            if let install = state.install, install.running {
                Text(install.lines.last.map { "Homebrew: \($0)" } ?? "Homebrew: starting…").font(.system(size: CastleScale.caption, design: .monospaced))
                    .foregroundStyle(p.text2).lineLimit(1).accessibilityIdentifier("first-run-engine-install-line")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("first-run-engine")
    }

    private func link(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize()
            .accessibilityIdentifier("first-run-engine-\(id)")
    }
}
