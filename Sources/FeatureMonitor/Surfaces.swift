import ComposableArchitecture
import DeskKit
import CastleDesign
import SwiftUI

/// The snapshot surfaces of the Activity Monitor page (rendered by CastleUIRender), one per state.
public enum MonitorSurfaces {
    static func surface(_ name: String, scenario: Scenario = .busy20, state: @escaping @MainActor @Sendable () -> MonitorFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "monitor.\(name)", scenario: scenario) {
            AnyView(PaletteRootPage { MonitorView(store: Store(initialState: state()) { MonitorFeature() }) })
        }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("loading") { var s = MonitorFeature.State(); s.phase = .loading; return s },
        surface("list") { MonitorFixtures.busy() },
        surface("selected") { MonitorFixtures.selected() },
        surface("sorted") { MonitorFixtures.sorted() },
        surface("folded") { MonitorFixtures.folded() },
        surface("paused") { MonitorFixtures.paused() },
        surface("all-stopped", scenario: .allStopped) { MonitorFixtures.allStopped() },
        surface("empty", scenario: .empty) { MonitorFixtures.empty() },
        surface("error", scenario: .error) { MonitorFixtures.failed() },
        surface("long-names") { MonitorFixtures.longNames() },
        surface("many-rows") { MonitorFixtures.many() },
    ]
}

/// The palette root a page is drawn in.
struct PaletteRootPage<Content: View>: View {
    let content: Content
    init(@ViewBuilder content: () -> Content) { self.content = content() }
    var body: some View { PaletteRoot { content }.environment(\.isStaticRender, true) }
}
