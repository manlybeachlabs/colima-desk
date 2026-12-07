import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import SwiftUI

/// Sample volumes for the snapshots (the fake world has six; the long-name and many-row pictures need more).
enum VolumesSamples {
    static let epoch = Date(timeIntervalSince1970: 1_780_000_000)

    static func compose(_ project: String, _ name: String, _ size: Int64, usedBy: String) -> Volume {
        Volume(name: "\(project)_\(name)", created: epoch, sizeBytes: size, usedBy: [usedBy],
               labels: ["com.docker.compose.project": project, "com.docker.compose.volume": name])
    }

    static let six: [Volume] = [
        compose("shop", "db-data", 412 << 20, usedBy: "shop-db-1"),
        compose("shop", "redis-data", 18 << 20, usedBy: "shop-redis-1"),
        compose("blog", "wp-content", 96 << 20, usedBy: "blog-wordpress-1"),
        compose("blog", "mysql-data", 230 << 20, usedBy: "blog-mysql-1"),
        compose("metrics", "prom-data", 1_200 << 20, usedBy: "metrics-prometheus-1"),
        Volume(name: "scratch", created: epoch, sizeBytes: 4 << 20),
    ]

    static let longNames: [Volume] = [
        Volume(name: "a-very-long-volume-name-that-keeps-going-and-going-for-a-data-warehouse-staging-environment_postgres-data", created: epoch, sizeBytes: 3_400 << 20,
               usedBy: ["a-very-long-volume-name-that-keeps-going-and-going-for-a-data-warehouse-staging-environment-postgres-1"]),
        Volume(name: "x", created: epoch, sizeBytes: nil),
        Volume(name: "shared-by-many", created: epoch, sizeBytes: 12 << 20, usedBy: ["api-1", "worker-1", "worker-2", "scheduler-1"]),
    ]

    static let many: [Volume] = (1...60).map { i in
        Volume(name: String(format: "project-%02d_data", i), created: epoch, sizeBytes: Int64(i) * (7 << 20), usedBy: i % 3 == 0 ? [] : ["project-\(i)-app-1"])
    }
}

/// The snapshot surfaces of the Volumes page (rendered by CastleUIRender), one per state; the page never reads the fake world here.
public enum VolumesSurfaces {
    @MainActor private static func page(_ state: VolumesFeature.State, engine: EngineState = .running(machine: "default")) -> AnyView {
        var state = state
        state.$selectedMachine.withLock { $0 = "default" }
        state.$engine.withLock { $0 = engine }
        let store = Store(initialState: state) { VolumesFeature() }
        return AnyView(PaletteRoot { VolumesView(store: store, autoload: false) }.environment(\.isStaticRender, true))
    }

    private static func loaded(_ volumes: [Volume], selection: String? = nil, query: String = "", dialog: VolumesFeature.Dialog? = nil, toast: String? = nil,
                               create: NewVolumeFeature.State? = nil) -> VolumesFeature.State {
        VolumesFeature.State(status: .loaded, volumes: volumes, selection: selection, query: query, create: create, dialog: dialog, toast: toast)
    }

    @MainActor private static func sheet(_ state: NewVolumeFeature.State) -> AnyView {
        let store = Store(initialState: state) { NewVolumeFeature() }
        return AnyView(PaletteRoot { NewVolumeSheet(store: store) }.environment(\.isStaticRender, true).padding(CastleSpace.xl))
    }

    public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "volumes.list") { page(loaded(VolumesSamples.six)) },
        SnapshotSurface(id: "volumes.loading") { page(VolumesFeature.State(status: .loading)) },
        SnapshotSurface(id: "volumes.empty", scenario: .empty) { page(loaded([])) },
        SnapshotSurface(id: "volumes.selected") { page(loaded(VolumesSamples.six, selection: "shop_db-data")) },
        SnapshotSurface(id: "volumes.selected-unused") { page({ var s = loaded(VolumesSamples.six, selection: "scratch"); s.inactiveOpen = true; return s }()) },
        // Owner's last notes (T2): the Unused fold open; nothing in use (the line above the folded header).
        SnapshotSurface(id: "volumes.unused-open") { page({ var s = loaded(VolumesSamples.six); s.inactiveOpen = true; return s }()) },
        SnapshotSurface(id: "volumes.none-in-use") { page(loaded(VolumesSamples.six.map { var v = $0; v.usedBy = []; return v })) },
        SnapshotSurface(id: "volumes.error", scenario: .error) {
            page(VolumesFeature.State(status: .failed(DeskError(.dockerUnreachable, "Docker does not answer on machine default", recovery: "Start the machine and try again"))))
        },
        SnapshotSurface(id: "volumes.long-names") { page(loaded(VolumesSamples.longNames, selection: "shared-by-many")) },
        SnapshotSurface(id: "volumes.many", height: 800) { page(loaded(VolumesSamples.many, selection: "project-03_data")) },
        SnapshotSurface(id: "volumes.search-none") { page(loaded(VolumesSamples.six, query: "zzz")) },
        SnapshotSurface(id: "volumes.new", width: 520, height: 300) { sheet(NewVolumeFeature.State(machine: "default")) },
        SnapshotSurface(id: "volumes.sheet-new", width: 520, height: 300) { sheet(NewVolumeFeature.State(machine: "default")) },
        SnapshotSurface(id: "volumes.sheet-invalid", width: 520, height: 320) {
            sheet(NewVolumeFeature.State(machine: "default", existing: ["scratch"], name: "scratch"))
        },
        SnapshotSurface(id: "volumes.sheet-importing", width: 520, height: 320) {
            sheet({
                var s = NewVolumeFeature.State(machine: "default", name: "notes")
                s.importFile = URL(fileURLWithPath: "/Users/me/Downloads/notes.tar")
                s.isCreating = true
                s.importProgress = UploadProgress(sentBytes: 3 << 20, totalBytes: 8 << 20)
                return s
            }())
        },
        SnapshotSurface(id: "volumes.sheet-import-failed", width: 520, height: 340) {
            sheet({
                var s = NewVolumeFeature.State(machine: "default", name: "notes", failure: "Docker could not unpack this file: unexpected EOF. Choose a .tar archive.")
                s.importFile = URL(fileURLWithPath: "/Users/me/Downloads/photo.png")
                return s
            }())
        },
        SnapshotSurface(id: "volumes.sorted-size") { page({ var s = loaded(VolumesSamples.six); s.sort = .size; s.ascending = false; return s }()) },
        SnapshotSurface(id: "volumes.confirm-delete") { page(loaded(VolumesSamples.six, selection: "scratch", dialog: .confirmDelete("scratch"))) },
        SnapshotSurface(id: "volumes.blocked-in-use") {
            page(loaded(VolumesSamples.six, selection: "shop_db-data", dialog: .blocked("shop_db-data", users: ["shop-db-1"])))
        },
        SnapshotSurface(id: "volumes.confirm-prune") { page(loaded(VolumesSamples.six, dialog: .confirmPrune(count: 1, bytes: 4 << 20))) },
        SnapshotSurface(id: "volumes.prune-none") { page(loaded(VolumesSamples.six.filter { !$0.usedBy.isEmpty })) },
        SnapshotSurface(id: "volumes.waiting-docker", scenario: .allStopped) {
            page({ var s = VolumesFeature.State(machine: "default"); s.dockerWait = DockerWait(machine: "default", since: VolumesSamples.epoch); return s }())
        },
        SnapshotSurface(id: "volumes.toast") { page(loaded(VolumesSamples.six.dropLast(), toast: "Removed 1 volume · freed 4.2 MB")) },
    ] + EngineOffSamples.states.map { item in
        SnapshotSurface(id: "volumes.engine-off.\(item.name)", scenario: item.scenario) { page(loaded(VolumesSamples.six), engine: item.state) }
    }
}
