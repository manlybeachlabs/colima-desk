import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the Containers page (rendered by CastleUIRender), one per state. The renderer draws in one pass, so each surface
/// starts from a filled state (`ContainersSamples`) with quiet clients instead of loading from the fake world.
public enum ContainersSurfaces {
    public static let surfaces: [SnapshotSurface] = [
        surface("loading") { state in state.hasLoaded = false; state.containers = []; state.loadingVisible = true },
        surface("empty") { state in state.containers = [] },
        // D-042, parity C17: Docker Desktop on the Mac, the empty state offers Migrate from Docker Desktop….
        surface("empty-migrate") { state in state.containers = []; state.dockerDesktopFound = true },
        surface("empty-not-target", machine: "work") { state in
            state.containers = []
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
        },
        surface("removed") { state in state.removedName = "shop-web-1" },
        surface("engine-off.stopped") { state in
            state.containers = []
            state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: "work") }
        },
        surface("engine-off.starting") { state in
            state.containers = []
            state.$engine.withLock { $0 = .starting(machine: "default", progress: ContainersSamples.startProgress) }
        },
        // T12: Colima says running, Docker has not answered yet: still the starting state (never blank), the start's time going on.
        surface("engine-off.docker-starting") { state in
            state.containers = []
            state.error = .machineNotRunning("default")
            state.machineStatusSeen = .running
            state.dockerStarting = ContainersFeature.State.DockerStarting(since: Date(timeIntervalSinceReferenceDate: 0), elapsedBefore: 9)
        },
        surface("engine-off.none", machine: nil) { state in state.containers = [] },
        surface("engine-off.failed") { state in
            state.containers = []
            var progress = ContainersSamples.startProgress
            progress.error = DeskError(.commandFailed, "the virtual machine could not start")
            state.$engine.withLock { $0 = .startFailed(machine: "default", progress: progress) }
        },
        surface("group-logs") { state in
            state.selection = .group("shop")
            if let project = state.project("shop") {
                var detail = DetailFeature.State(machine: "default", target: .group(project), tab: .logs)
                detail.logs?.append(sourced: ContainersSamples.projectLogLines)
                detail.logs?.stream = .streaming
                state.detail = detail
            }
        },
        surface("list") { _ in },
        surface("hover", hovered: ContainersSamples.busy[6].id) { _ in },
        surface("group-hover", hovered: "blog") { _ in },
        surface("selected") { state in select(ContainersSamples.busy[7], &state) },
        surface("group-selected") { state in
            state.selection = .group("shop")
            if let project = state.project("shop") { state.detail = DetailFeature.State(machine: "default", target: .group(project)) }
        },
        surface("collapsed") { state in state.collapsed = ["shop", "blog"] },
        // Owner's last notes (T2): the inactive rows open under their header; nothing running (the page says so above the folded header);
        // a project with nothing running in the fold, folded itself.
        surface("inactive-open") { state in state.inactiveOpen = true },
        surface("inactive-none-active") { state in
            for index in state.containers.indices where state.containers[index].state.isRunning || state.containers[index].state == .paused {
                state.containers[index].state = .exited
            }
        },
        surface("inactive-project") { state in
            for index in state.containers.indices where state.containers[index].composeProject == "blog" { state.containers[index].state = .exited }
            state.inactiveOpen = true
        },
        surface("search") { state in state.search = "nginx" },
        surface("search-none") { state in state.search = "zzz" },
        surface("running") { state in state.filter = .running },
        // Parity C8 and C13: Show Stopped sorted by status; several rows selected; the one question for all of them.
        surface("stopped-by-status") { state in state.filter = .stopped; state.sort = .status },
        surface("sorted-created") { state in state.sort = .created },
        surface("multi-selected") { state in state.selectedRows = Set(state.visibleOrder.prefix(4)).union([.container(ContainersSamples.busy[17].id)]) },
        surface("multi-delete-confirm") { state in
            state.selectedRows = [.group("blog"), .container(ContainersSamples.busy[16].id), .container(ContainersSamples.busy[17].id)]
            state.deleteTarget = .many(projects: ["blog"], ids: [ContainersSamples.busy[16].id, ContainersSamples.busy[17].id], anyRunning: true)
        },
        surface("busy-row") { state in
            select(ContainersSamples.busy[6], &state)
            state.busy[ContainersSamples.busy[6].id] = .stop
        },
        surface("delete-confirm") { state in
            select(ContainersSamples.busy[0], &state)
            state.deleteTarget = .container(id: ContainersSamples.busy[0].id, name: ContainersSamples.busy[0].name, running: true)
        },
        surface("toast") { state in state.toast = "Copied" },
        surface("long-names") { state in
            state.containers = ContainersSamples.longNames
            select(ContainersSamples.longNames[0], &state)
        },
        surface("many") { state in state.containers = ContainersSamples.many },
        surface("error") { state in
            state.containers = []
            state.error = DeskError(.dockerUnreachable, "Docker on default does not answer", recovery: "Restart the machine")
        },
        surface("machine-stopped") { state in
            state.containers = []
            state.error = .machineNotRunning("default")
            state.machineStatusSeen = .stopped
        },
        surface("machine-stopping") { state in
            state.containers = []
            state.error = .machineNotRunning("default")
            state.machineStopping = true
        },
        surface("no-machine", machine: nil) { state in state.containers = [] },
        surface("no-colima", machine: nil) { state in
            state.containers = []
            state.machinesError = .colimaNotInstalled
            state.$engine.withLock { $0 = .noColima }
        },
        surface("machines-error", machine: nil) { state in
            state.$engine.withLock { $0 = .unknown }
            state.containers = []
            state.machinesError = DeskError(.commandFailed, "fake colima fails every command (scenario error)", recovery: "Run colima list in a terminal for the full output")
        },
        surface("tab-logs") { state in
            select(ContainersSamples.busy[0], &state)
            state.detail?.tab = .logs
        },
    ] + LogsSurfaces.surfaces + StatsSurfaces.surfaces + FilesSurfaces.surfaces

    static func select(_ container: Container, _ state: inout ContainersFeature.State) {
        state.selection = .container(container.id)
        var detail = DetailFeature.State(machine: "default", target: .container(container.id), container: container)
        detail.info.details = ContainersSamples.details(container)
        state.detail = detail
    }

    /// A loaded page of `machine`. `loadedMachine` is set, or the page's reload on show would clear the state to "Loading containers…".
    static func baseState(machine: String?) -> ContainersFeature.State {
        var state = ContainersFeature.State(containers: ContainersSamples.busy, hasLoaded: true)
        state.$machine.withLock { $0 = machine }
        // Shared values live for the whole render: each surface starts from "target unknown".
        state.$dockerTarget.withLock { $0 = nil }
        state.$engine.withLock { $0 = machine.map { .running(machine: $0) } ?? .noMachine }
        state.loadedMachine = machine
        return state
    }

    static func surface(_ name: String, machine: String? = "default", hovered: String? = nil,
                        _ edit: @escaping @Sendable (inout ContainersFeature.State) -> Void) -> SnapshotSurface {
        SnapshotSurface(id: "containers.\(name)") {
            var state = baseState(machine: machine)
            edit(&state)
            let store = Store(initialState: state) { ContainersFeature() } withDependencies: {
                $0.containersClient = .quiet
                $0.machinesClient.list = { try await Task.sleep(for: .seconds(31_536_000)); return [] }
                $0.hostClient = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in })
            }
            return AnyView(PaletteRoot { ContainersView(store: store, hovered: hovered) }.environment(\.isStaticRender, true))
        }
    }
}

extension ContainersClient {
    /// A client that answers nothing (lists never return, actions do nothing): the snapshot surfaces draw their given state.
    static let quiet = ContainersClient(
        list: { _ in try await Task.sleep(for: .seconds(31_536_000)); throw CancellationError() },
        inspect: { _, _ in try await Task.sleep(for: .seconds(31_536_000)); throw CancellationError() },
        start: { _, _ in }, stop: { _, _ in }, restart: { _, _ in }, kill: { _, _ in }, killSignal: { _, _, _ in }, pause: { _, _ in }, unpause: { _, _ in },
        projectAction: { _, _, _ in [] }, removeProject: { _, _, _ in [] }, remove: { _, _, _ in },
        logs: { _, _, _ in .finished() }, events: { _ in .finished() }
    )
}
