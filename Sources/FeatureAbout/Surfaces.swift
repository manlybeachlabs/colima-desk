import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Fixed states of the About page for snapshots and tests (an offscreen render runs no effects).
enum AboutFixtures {
    static func loaded(colima: String?, krunkit: String?, toast: String? = nil) -> AboutFeature.State {
        var state = AboutFeature.State()
        state.load = .loaded
        state.appVersion = "0.2.0 (12)"
        state.macOSVersion = "26.1.0"
        state.colimaVersion = colima
        state.tools = [.init(.colima, version: colima), .init(.krunkit, version: krunkit)]
        state.toast = toast
        return state
    }
}

/// The snapshot surfaces of the About page (rendered by CastleUIRender, light and dark).
public enum AboutSurfaces {
    static func surface(_ name: String, scenario: Scenario = .busy20, width: Double = 1040, height: Double = 680,
                        state: @escaping @MainActor @Sendable () -> AboutFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "about.\(name)", scenario: scenario, width: width, height: height) {
            AnyView(PaletteRoot { AboutPageView(store: Store(initialState: state()) { AboutFeature() }) }.environment(\.isStaticRender, true))
        }
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("about") { AboutFixtures.loaded(colima: "0.10.3", krunkit: "1.3.2") },
        surface("about-large", width: 1280, height: 800) { AboutFixtures.loaded(colima: "0.10.3", krunkit: "1.3.2") },
        surface("about-no-colima", scenario: .noColima) { AboutFixtures.loaded(colima: nil, krunkit: nil) },
        surface("about-loading") { AboutFeature.State() },
        surface("about-copied") { AboutFixtures.loaded(colima: "0.10.3", krunkit: "1.3.2", toast: AboutWords.copied) },
        // The Licences sheet the page opens (EV2-11, moved from the Settings About tab).
        SnapshotSurface(id: "about.licences-sheet", scenario: .busy20, width: 600, height: 520) {
            var model = LicensesSheetModel(rows: AboutLicences.rows)
            model.toggle("Lima")
            return AnyView(PaletteRoot { LicensesSheetView(model) }.environment(\.isStaticRender, true))
        },
    ]
}
