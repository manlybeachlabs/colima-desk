import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Snapshot surfaces of the Logs and Terminal tabs (ids `containers-logs.<state>` and `containers-terminal.<state>`).
/// The container detail page lists them with its own (`ContainersSurfaces`).
public enum LogsTerminalSurfaces {
    @MainActor static func logs(_ make: (inout LogsFeature.State) -> Void = { _ in }, lines: [LogLine] = LogsSamples.lines(40), stream: LogsFeature.State.StreamState = .streaming) -> AnyView {
        var state = LogsFeature.State(lines: lines, stream: stream)
        make(&state)
        let store = Store(initialState: state) { LogsFeature() } withDependencies: {
            $0.containersClient.logs = { _, _, _ in AsyncThrowingStream { _ in } }
        }
        return AnyView(PaletteRoot { LogsView(store: store) }.environment(\.isStaticRender, true))
    }

    @MainActor static func terminal(_ status: TerminalFeature.State.Status, text: String, shell: TerminalFeature.Shell = .sh) -> AnyView {
        var state = TerminalFeature.State(machine: "default", containerID: "dev-ubuntu")
        state.status = status
        state.shell = shell
        state.transcript.feed(Array(text.utf8))
        let store = Store(initialState: state) { TerminalFeature() } withDependencies: {
            $0.execClient.container = { _, _, _, _ in throw CancellationError() }
        }
        return AnyView(PaletteRoot { TerminalView(store: store) }.environment(\.isStaticRender, true))
    }

    static let prompt = "Welcome to dev-ubuntu\r\n/ # ls\r\nbin  etc  home  usr  var\r\n/ # "

    public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "containers-logs.following", width: 900, height: 560) { logs() },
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
        SnapshotSurface(id: "containers-logs.many-rows", width: 900, height: 560) { logs({ $0.droppedLines = 40_000 }, lines: LogsSamples.lines(10_000)) },
        SnapshotSurface(id: "containers-logs.ended", width: 900, height: 560) { logs(stream: .ended) },
        SnapshotSurface(id: "containers-logs.empty", width: 900, height: 560) { logs(lines: [], stream: .streaming) },
        SnapshotSurface(id: "containers-logs.connecting", width: 900, height: 560) { logs(lines: [], stream: .connecting) },
        SnapshotSurface(id: "containers-logs.error", width: 900, height: 560) {
            logs(lines: [], stream: .failed(DeskError(.dockerUnreachable, "Docker is not answering on this machine", recovery: "Start the machine and try again")))
        },
        SnapshotSurface(id: "containers-terminal.connected", width: 900, height: 560) { terminal(.connected, text: prompt) },
        SnapshotSurface(id: "containers-terminal.bash", width: 900, height: 560) { terminal(.connected, text: "root@dev-ubuntu:/# ", shell: .bash) },
        SnapshotSurface(id: "containers-terminal.connecting", width: 900, height: 560) { terminal(.connecting, text: "") },
        SnapshotSurface(id: "containers-terminal.ended", width: 900, height: 560) { terminal(.ended(exitCode: 0), text: prompt + "exit\r\n") },
        SnapshotSurface(id: "containers-terminal.waiting", width: 900, height: 560) { terminal(.waitingForContainer, text: prompt) },
        SnapshotSurface(id: "containers-terminal.not-running", width: 900, height: 560) {
            terminal(.failed(DeskError(.invalidInput, "Container hello-alpine is not running", recovery: "Start it first")), text: "")
        },
    ]
}
