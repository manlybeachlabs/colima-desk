import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Snapshot surfaces of the Logs tab (ids `containers-logs.<state>`).
/// The container detail page lists them with its own (`ContainersSurfaces`).
public enum LogsSurfaces {
    @MainActor static func logs(_ make: (inout LogsFeature.State) -> Void = { _ in }, lines: [LogLine] = LogsSamples.lines(40), stream: LogsFeature.State.StreamState = .streaming) -> AnyView {
        // Each surface keeps its wrap and text size in its own throwaway suite (never the renderer's defaults, never shared between surfaces).
        let defaults = UserDefaults(suiteName: NSTemporaryDirectory() + "castle-render-logs-\(UUID().uuidString)") ?? .standard
        var state = withDependencies { $0.defaultAppStorage = defaults } operation: { LogsFeature.State(lines: lines, stream: stream) }
        make(&state)
        let store = Store(initialState: state) { LogsFeature() } withDependencies: {
            $0.containersClient.logs = { _, _, _ in AsyncThrowingStream { _ in } }
        }
        return AnyView(PaletteRoot { LogsView(store: store) }.environment(\.isStaticRender, true))
    }

    public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "containers-logs.following", width: 900, height: 560) { logs() },
        // The width the tab really gets at the default window (m3-rev-2-05): the bar falls back to icons.
        SnapshotSurface(id: "containers-logs.detail-width", width: 760, height: 560) { logs() },
        SnapshotSurface(id: "containers-logs.narrow", width: 560, height: 560) { logs() },
        SnapshotSurface(id: "containers-logs.paused", width: 900, height: 560) { logs { $0.isFollowing = false; $0.newLinesWhilePaused = 12 } },
        SnapshotSurface(id: "containers-logs.search", width: 900, height: 560) {
            logs { $0.search = "slow query"; $0.recomputeMatches(); $0.currentMatch = 1; $0.isFollowing = false }
        },
        SnapshotSurface(id: "containers-logs.search-none", width: 900, height: 560) { logs { $0.search = "kernel panic"; $0.recomputeMatches() } },
        SnapshotSurface(id: "containers-logs.no-timestamps", width: 900, height: 560) { logs { $0.showsTimestamps = false } },
        SnapshotSurface(id: "containers-logs.colours", width: 900, height: 560) { logs({ $0.rendersColours = true }, lines: LogsSamples.coloured) },
        SnapshotSurface(id: "containers-logs.colours-stripped", width: 900, height: 560) { logs(lines: LogsSamples.coloured) },
        SnapshotSurface(id: "containers-logs.selected", width: 900, height: 560) { logs { $0.selection = Set($0.lines.prefix(5).suffix(3).map(\.id)) } },
        SnapshotSurface(id: "containers-logs.long-lines", width: 900, height: 560) { logs(lines: LogsSamples.lines(6) + [LogsSamples.longLine] + LogsSamples.lines(4)) },
        // Parity C12: View > Wrap Log Lines off (the long line runs on), and the text two steps bigger (⌘+ twice).
        SnapshotSurface(id: "containers-logs.no-wrap", width: 900, height: 560) {
            logs({ $0.$wrapsLines.withLock { $0 = false } }, lines: LogsSamples.lines(6) + [LogsSamples.longLine] + LogsSamples.lines(4))
        },
        SnapshotSurface(id: "containers-logs.text-bigger", width: 900, height: 560) { logs { $0.$textSize.withLock { $0 = 14 } } },
        SnapshotSurface(id: "containers-logs.many-rows", width: 900, height: 560) { logs({ $0.droppedLines = 40_000 }, lines: LogsSamples.lines(10_000)) },
        SnapshotSurface(id: "containers-logs.ended", width: 900, height: 560) { logs(stream: .ended) },
        SnapshotSurface(id: "containers-logs.empty", width: 900, height: 560) { logs(lines: [], stream: .streaming) },
        SnapshotSurface(id: "containers-logs.connecting", width: 900, height: 560) { logs(lines: [], stream: .connecting) },
        SnapshotSurface(id: "containers-logs.error", width: 900, height: 560) {
            logs(lines: [], stream: .failed(DeskError(.dockerUnreachable, "Docker is not answering on this machine", recovery: "Start the machine and try again")))
        },
    ]
}
