import ComposableArchitecture
import DeskKit
import CastleDesign
import SwiftUI

/// The snapshot surfaces of the Activity Monitor page (rendered by CastleUIRender), one per state.
public enum MonitorSurfaces {
    static func surface(_ name: String, scenario: Scenario = .busy20, engine: EngineState = .running(machine: "default"),
                        state: @escaping @MainActor @Sendable () -> MonitorFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "monitor.\(name)", scenario: scenario) {
            var initial = state()
            initial.$engine.withLock { $0 = engine }
            return AnyView(PaletteRootPage { MonitorView(store: Store(initialState: initial) { MonitorFeature() }) })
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
        // Parity A1: Stop asks for the selected row; the toast after it.
        surface("stop-dialog") { var s = MonitorFixtures.selected(); s.pendingStop = s.stopTarget; return s },
        surface("stopped-toast") { var s = MonitorFixtures.selected(); s.frequency = .everyFiveSeconds; s.toast = "Stopped \(s.stopTarget?.name ?? "")"; return s },
    ] + EngineOffSamples.states.map { item in
        surface("engine-off.\(item.name)", scenario: item.scenario, engine: item.state) { item.name == "none" ? MonitorFixtures.empty() : MonitorFixtures.allStopped() }
    }
}

/// The palette root a page is drawn in.
struct PaletteRootPage<Content: View>: View {
    let content: Content
    init(@ViewBuilder content: () -> Content) { self.content = content() }
    var body: some View { PaletteRoot { content }.environment(\.isStaticRender, true) }
}
