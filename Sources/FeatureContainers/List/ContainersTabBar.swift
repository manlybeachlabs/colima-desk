import CastleDesign
import SwiftUI

// DS-REQUEST: Castle `CastleTabBar` has no accessibility id per tab, so a smoke cannot press one. This is a copy of it with an `ids` argument;
// replace it with `CastleTabBar(…, ids:)` once CastleDesign has that.

/// The pill tab bar of the detail column (copied from Castle `CastleTabBar`), one id per tab.
struct ContainersTabBar: View {
    @Environment(\.palette) private var p
    let titles: [String]
    let ids: [String]
    let selection: Int
    let onSelect: (Int) -> Void
    @State private var hover: Int?

    var body: some View {
        HStack(spacing: 1) {
            ForEach(titles.indices, id: \.self) { index in
                let chosen = index == selection
                let hot = hover == index && !chosen
                Button { onSelect(index) } label: {
                    Text(titles[index]).font(.castle(.body, .medium))
                        .foregroundStyle(chosen ? p.text : p.text2)
                        .padding(.horizontal, CastleSpace.m).frame(minHeight: 26)
                        .background {
                            if chosen { Capsule().fill(p.segmentChosen).shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5) }
                            else if hot { Capsule().fill(p.hover) }
                        }
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain).focusEffectDisabled()
                .onHover { hover = $0 ? index : (hover == index ? nil : hover) }
                .accessibilityLabel(titles[index]).accessibilityAddTraits(chosen ? .isSelected : [])
                .accessibilityIdentifier(ids[index])
            }
        }
        .padding(2)
        .background(Capsule().fill(p.fill))
        .accessibilityElement(children: .contain)
    }
}
