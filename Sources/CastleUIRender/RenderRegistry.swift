import CastleDesign
import DeskKit
import DeskTerminal
import SwiftUI
import FeatureAbout
import FeatureCommands
import FeatureContainers
import FeatureFirstRun
import FeatureImages
import FeatureKubernetes
import FeatureMachines
import FeatureMenuBar
import FeatureMigrate
import FeatureMonitor
import FeatureNetworks
import FeatureSettings
import FeatureShell
import FeatureVolumes

/// Every snapshot surface of the app, in one list: each feature's `Surfaces.swift` is added here once.
/// A new feature or a design gallery adds one line; the renderer, the sheet and the smoke ids read only this list.
enum RenderRegistry {
    @MainActor static var surfaces: [SnapshotSurface] {
        let lists: [[SnapshotSurface]] = [
            ShellSurfaces.surfaces, ContainersSurfaces.surfaces, MachinesSurfaces.surfaces, ImagesSurfaces.surfaces,
            VolumesSurfaces.surfaces, NetworksSurfaces.surfaces, KubernetesSurfaces.surfaces, MonitorSurfaces.surfaces,
            CommandsSurfaces.surfaces, SettingsSurfaces.surfaces, FirstRunSurfaces.surfaces, MenuBarSurfaces.surfaces,
            TerminalSurfaces.surfaces, NewContainerSurfaces.surfaces, CreateNetworkSurfaces.surfaces, AboutSurfaces.surfaces,
            MigrateSurfaces.surfaces,
            // The machine-ux shared pieces of CastleDesign (CastleDesign cannot see SnapshotSurface, so they are wrapped here).
            SharedPiecesGallery.surfaces.map { s in
                SnapshotSurface(id: "design.\(s.id)", width: s.width, height: s.height) { AnyView(PaletteRoot { s.make() }.environment(\.isStaticRender, true)) }
            },
        ]
        // `--selftest` adds two surfaces that prove the renderer: one that draws, one that stays blank (the planted defect).
        let selftest: [SnapshotSurface] = CommandLine.arguments.contains("--selftest") ? [
            SnapshotSurface(id: "_selftest.draws", width: 200, height: 120) {
                AnyView(VStack { Text("Colima Desk").font(.title); Circle().fill(.blue).frame(width: 40, height: 40); Text("selftest") }.padding())
            },
            SnapshotSurface(id: "_selftest.blank", width: 200, height: 120) { AnyView(Color.clear) },
        ] : []
        return (lists + [selftest]).flatMap { $0 }.sorted { ($0.id, $0.scenario.rawValue) < ($1.id, $1.scenario.rawValue) }
    }
}
