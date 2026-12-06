import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// First run's engine line under the create caption (D-039), the same words as the empty Machines page: the line, an (i) with what Krunkit
/// gives and costs, "Use Apple Virtualization instead" / "Use Krunkit instead". Installing Krunkit is the tools step's (D-040).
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
                // Install Krunkit lives in the tools step (D-040: one install surface): "Use Krunkit instead" without Krunkit goes back there.
                HStack(spacing: CastleSpace.m) {
                    if state.showsUseVZ { link(EngineWords.useVZ, id: "use-vz") { store.send(.useVZTapped) } }
                    if state.showsUseKrunkit { link(EngineWords.useKrunkit, id: "use-krunkit") { store.send(.useKrunkitTapped) } }
                }
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("first-run-engine")
    }

    private func link(_ title: String, id: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.plain).font(.castle(.caption)).foregroundStyle(p.link).fixedSize()
            .accessibilityIdentifier("first-run-engine-\(id)")
    }
}
