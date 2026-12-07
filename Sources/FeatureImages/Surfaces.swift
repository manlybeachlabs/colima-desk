import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import SwiftUI

/// The snapshot surfaces of the Images page (rendered by CastleUIRender): one per state.
/// States are set directly (no effects run), with fixed images so every picture is the same on every run.
public enum ImagesSurfaces {
    static let now = Date(timeIntervalSince1970: 1_764_579_600)

    typealias Seed = (tag: String, mb: Int64, days: Double, containers: Int)

    static let seeds: [Seed] = [
        ("nginx:1.27", 192, 3, 2), ("node:22-alpine", 160, 6, 3), ("postgres:16", 438, 9, 2), ("redis:7", 117, 12, 0),
        ("python:3.12-slim", 155, 15, 1), ("wordpress:6", 702, 18, 1), ("mysql:8.4", 603, 21, 1), ("alpine:3.20", 8, 24, 0),
        ("prom/prometheus:v3.0.0", 300, 27, 1), ("grafana/grafana:11.3.0", 473, 30, 1), ("ubuntu:24.04", 101, 33, 0),
    ]

    static func make(_ index: Int, _ seed: Seed) -> ContainerImage {
        let id: String = "sha256:" + String(format: "%064x", 0xA11CE + index * 7919)
        let created: Date = now.addingTimeInterval(-seed.days * 86_400)
        return ContainerImage(id: id, tags: [seed.tag], sizeBytes: seed.mb << 20, created: created, containers: seed.containers,
                              architecture: seed.tag == "mysql:8.4" ? "amd64" : "arm64")
    }

    static let dangling = ContainerImage(id: "sha256:" + String(format: "%064x", 0xDEAD), tags: [], sizeBytes: 88 << 20,
                                         created: now.addingTimeInterval(-40 * 86_400))

    static let busy: [ContainerImage] = {
        var list: [ContainerImage] = []
        for (i, seed) in seeds.enumerated() { list.append(make(i, seed)) }
        list.append(dangling)
        return list
    }()

    static let longNames: [ContainerImage] = {
        let tag = "registry.internal.example.com:5000/organisation/team/a-very-long-repository-name-that-keeps-going:2024.12.05-build.4711-release-candidate"
        let id: String = "sha256:" + String(format: "%064x", 0xBEEF)
        let long = ContainerImage(id: id, tags: [tag], sizeBytes: 2_345 << 20, created: now.addingTimeInterval(-400 * 86_400), containers: 12)
        return Array(busy.prefix(3)) + [long]
    }()

    static let many: [ContainerImage] = {
        var list: [ContainerImage] = []
        for i in 0..<60 {
            let id: String = "sha256:" + String(format: "%064x", 0xC0DE + i * 104729)
            let tag: String = "team/service-\(i):v\(i % 7).\(i)"
            let size: Int64 = Int64(20 + i * 13) << 20
            let created: Date = now.addingTimeInterval(-Double(i) * 36_000)
            list.append(ContainerImage(id: id, tags: [tag], sizeBytes: size, created: created, containers: i % 4 == 0 ? 1 : 0))
        }
        return list
    }()

    @MainActor static func state(_ images: [ContainerImage], _ edit: (inout ImagesFeature.State) -> Void = { _ in }) -> ImagesFeature.State {
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        state.images = images
        state.phase = .loaded
        state.loadedMachine = "default"
        state.now = now
        edit(&state)
        return state
    }

    @MainActor static func page(_ state: ImagesFeature.State, engine: EngineState? = nil, isStatic: Bool = true) -> AnyView {
        var state = state
        state.nativeArch = "arm64"   // the picture does not depend on the Mac that renders it
        state.$engine.withLock { $0 = engine ?? .running(machine: state.machine ?? "default") }
        let store = Store(initialState: state) { ImagesFeature() }
        return AnyView(PaletteRoot { ImagesView(store: store).task {} }.environment(\.isStaticRender, isStatic))
    }

    @MainActor static func importSheet(_ phase: ImportFeature.State.Phase) -> AnyView {
        let store = Store(initialState: ImportFeature.State(machine: "default", file: URL(fileURLWithPath: "/Users/me/Downloads/redis-7.tar"), phase: phase)) { ImportFeature() }
        return AnyView(PaletteRoot { ImportSheetView(store: store) })
    }

    @MainActor static func sheet(_ state: PullFeature.State) -> AnyView {
        let store = Store(initialState: state) { PullFeature() }
        return AnyView(PaletteRoot { PullSheetView(store: store) })
    }

    static func surface(_ name: String, width: Double = 1040, height: Double = 680, _ make: @escaping @MainActor @Sendable () -> AnyView) -> SnapshotSurface {
        SnapshotSurface(id: "images.\(name)", scenario: .busy20, width: width, height: height, make: make)
    }

    static let layers: [PullFeature.Layer] = [
        .init(id: "a3b1c9d2e4f5", status: "Pull complete", current: 8 << 20, total: 8 << 20),
        .init(id: "b7c2d8e1f3a4", status: "Downloading", current: 5 << 20, total: 8 << 20),
        .init(id: "c9d3e5f7a1b2", status: "Downloading", current: 1 << 20, total: 8 << 20),
        .init(id: "d1e4f6a8b3c5", status: "Pulling fs layer"),
    ]

    public static let surfaces: [SnapshotSurface] = [
        surface("loading") { page({ var s = ImagesFeature.State(); s.$machine.withLock { $0 = "default" }; s.phase = .loading; s.loadedMachine = "default"; return s }(), isStatic: true) },
        surface("empty") { page(state([])) },
        surface("list-busy") { page(state(busy)) },
        surface("list-selected") { page(state(busy) { $0.selection = $0.rows[3].id }) },
        // "Used by" links in the link colour (never the white ink of a filled button: they vanished in light mode).
        surface("info-used-by") {
            page(state(busy) {
                $0.selection = $0.rows.first { $0.repository == "nginx" }?.id
                $0.users = [.init(id: "c1", name: "shop-web-1"), .init(id: "c2", name: "blog-proxy")]
            })
        },
        // Owner's last notes (T2): the Unused fold open.
        surface("unused-open") { page(state(busy) { $0.inactiveOpen = true }) },
        surface("list-sorted-size") { page(state(busy) { $0.sort = .size; $0.ascending = false }) },
        surface("list-search") { page(state(busy) { $0.search = "post" }) },
        surface("search-no-match") { page(state(busy) { $0.search = "zzz" }) },
        surface("list-long-names") { page(state(longNames) { $0.selection = $0.rows.last?.id }) },
        surface("list-many") { page(state(many)) },
        surface("error") { page({ var s = ImagesFeature.State(); s.$machine.withLock { $0 = "work" }; s.phase = .failed(DeskError(.commandFailed, "Docker refused the list of images")); s.loadedMachine = "work"; return s }()) },
        surface("delete-confirm") { page(state(busy) { $0.dialog = .delete($0.rows.first { $0.repository == "redis" }!) }) },
        surface("delete-blocked") { page(state(busy) { $0.dialog = .blocked($0.rows.first { $0.repository == "nginx" }!) }) },
        surface("prune-confirm") { page(state(busy) { $0.dialog = .prune }) },
        surface("prune-result") { page(state(busy.filter { !$0.isDangling }) { $0.pruneNote = .init(reclaimedBytes: 88 << 20, removed: 1) }) },
        surface("waiting-docker") {
            page({ var s = ImagesFeature.State(); s.$machine.withLock { $0 = "default" }; s.dockerWait = DockerWait(machine: "default", since: now); return s }(), isStatic: true)
        },
        surface("toast") { page(state(busy) { $0.toast = "Deleted redis:7" }) },
        surface("import-sending", width: 520, height: 300) { importSheet(.sending(UploadProgress(sentBytes: 46 << 20, totalBytes: 117 << 20))) },
        surface("import-done", width: 520, height: 300) { importSheet(.done(["redis:7"])) },
        surface("import-failed", width: 520, height: 320) {
            importSheet(.failed("Docker could not load this file: unexpected EOF. Choose an archive made by docker save."))
        },
        surface("pull-form", width: 640, height: 520) { sheet(PullFeature.State(machine: "default")) },
        surface("pull-results", width: 640, height: 620) {
            sheet({
                var s = PullFeature.State(machine: "default", reference: "post")
                s.results = CatalogData.images.filter { $0.name.contains("post") }
                return s
            }())
        },
        surface("pull-tags", width: 640, height: 520) {
            sheet({ var s = PullFeature.State(machine: "default", reference: "postgres:16"); s.tags = CatalogData.tags["postgres"] ?? []; return s }())
        },
        surface("pull-invalid", width: 640, height: 520) { sheet(PullFeature.State(machine: "default", reference: "Nginx Latest")) },
        surface("pull-progress", width: 640, height: 560) {
            sheet({ var s = PullFeature.State(machine: "default", reference: "postgres:16"); s.phase = .pulling; s.layers = layers; s.overall = "Pulling from postgres"; return s }())
        },
        surface("pull-done", width: 640, height: 400) {
            sheet({ var s = PullFeature.State(machine: "default", reference: "postgres:16"); s.phase = .done("postgres:16"); return s }())
        },
        surface("pull-failed", width: 640, height: 420) {
            sheet({ var s = PullFeature.State(machine: "default", reference: "acme/does-not-exist"); s.phase = .failed("pull access denied for acme/does-not-exist, repository does not exist or may require authorization"); return s }())
        },
    ] + EngineOffSamples.states.map { item in
        SnapshotSurface(id: "images.engine-off.\(item.name)", scenario: item.scenario) { page(state(busy), engine: item.state) }
    }
}
