import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation
import SwiftUI

/// Snapshot surfaces of the Stats tab: every state. The Containers page list adds `StatsSurfaces.surfaces` to its own.
public enum StatsSurfaces {
    /// Two minutes of invented but steady readings, summed over `members` containers.
    static func series(members: Int = 1) -> (points: [StatsPoint], totals: StatsTotals?) {
        let epoch = Date(timeIntervalSince1970: 1_800_000_000)
        var points: [StatsPoint] = []
        var totals: StatsTotals?
        for t in 0..<120 {
            let wave = sin(Double(t) / 9)
            let readings = (0..<members).map { m in
                ContainerStats(containerID: "c\(m)", time: epoch.addingTimeInterval(Double(t)), cpuPercent: 18 + wave * 9 + Double(m),
                               memoryBytes: Int64(300 + t + m * 20) << 20, memoryLimitBytes: 2 << 30,
                               networkRxBytes: Int64(t * 40_000 + Int(30_000 * (1 + wave)) * t), networkTxBytes: Int64(t * 12_000),
                               blockReadBytes: Int64(t * t * 800), blockWriteBytes: Int64(t * 60_000 + (t % 20) * 200_000))
            }
            StatsMath.append(readings, to: &points, previous: &totals)
        }
        return (points, totals)
    }

    @MainActor
    static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 900, height: Double = 640, _ initial: @escaping @MainActor @Sendable () -> StatsFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "containers.stats-\(id)", scenario: scenario, width: width, height: height) {
            AnyView(PaletteRoot { StatsView(store: Store(initialState: initial()) { StatsFeature() }) }.environment(\.isStaticRender, true))
        }
    }

    static func live(_ target: StatsTarget, members: Int = 1, paused: Bool = false) -> StatsFeature.State {
        var state = StatsFeature.State(target: target, machine: "default")
        let (points, totals) = series(members: members)
        state.points = points
        state.totals = totals
        state.memberCount = members
        state.phase = paused ? .paused : .live
        return state
    }

    public static let surfaces: [SnapshotSurface] = {
        let web = StatsTarget.container(id: "c0", name: "shop-web-1")
        return MainActor.assumeIsolated { [
            surface("loading") { var s = StatsFeature.State(target: web, machine: "default"); s.phase = .loading; return s },
            surface("live") { live(web) },
            surface("paused") { live(web, paused: true) },
            surface("group") { live(.group(name: "shop", ids: (0..<6).map { "c\($0)" }), members: 6) },
            surface("group-many") { live(.group(name: "metrics", ids: (0..<20).map { "c\($0)" }), members: 20) },
            surface("long-name") { live(.container(id: "c0", name: "an-extremely-long-container-name-that-keeps-going-and-going-and-going-and-going-forever-1")) },
            surface("not-running") { var s = StatsFeature.State(target: web, machine: "default"); s.isRunning = false; s.phase = .notRunning; return s },   // a stopped container: showing it asks for no readings (S45)
            surface("error", scenario: .error) {
                var s = StatsFeature.State(target: web, machine: "default")
                s.phase = .failed(message: "Docker is not answering", recovery: "Start the machine and try again")
                return s
            },
        ] }
    }()
}
