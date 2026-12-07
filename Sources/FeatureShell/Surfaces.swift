import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the window (rendered by CastleUIRender): every state of the sidebar, the picker and the toast.
/// The page column holds a stand-in page (FeatureShell cannot see the other features; their own surfaces show them).
public enum ShellSurfaces {
    public static let surfaces: [SnapshotSurface] = [
        surface("busy", .busy20) { state in
            state.unhealthyContainers = 1
        },
        surface("loading", .busy20, machines: [], select: nil) { state in
            state.load = .loading
        },
        surface("picker-open", .busy20) { state in
            state.pickerPresented = true
        },
        surface("empty", .empty, machines: [], select: nil) { state in
            state.pickerPresented = true
        },
        surface("no-colima", .noColima, machines: [], select: nil) { state in
            state.load = .failed(.colimaNotInstalled)
            state.pickerPresented = true
        },
        surface("error", .error, machines: [], select: nil) { state in
            state.load = .failed(DeskError(.commandFailed, "The machine list could not be read", recovery: "Check that colima runs, then try again"))
            state.pickerPresented = true
        },
        surface("many-machines", .busy20, machines: manyMachines, select: manyMachines[3].name) { state in
            state.pickerPresented = true
        },
        surface("long-name", .busy20, machines: manyMachines, select: manyMachines[0].name) { state in
            state.selection = .images
        },
        surface("kubernetes", .k8sOn, machines: [Machine(name: "default", status: .running, kubernetes: true)], select: "default") { state in
            state.selection = .pods
            state.podsNotRunning = 2
        },
        surface("badges", .busy20, machines: busyMachines + [Machine(name: "broken", status: .error)]) { state in
            state.unhealthyContainers = 3
            state.podsNotRunning = 12
            state.selection = .machines
        },
        surface("sidebar-hidden", .busy20) { state in
            state.sidebarVisible = false
        },
        surface("settings", .busy20) { state in
            state.selection = .settings
        },
        // D-041 (T15): the About row selected, just above Settings at the foot.
        surface("about", .busy20) { state in
            state.selection = .about
        },
        surface("stopped-machine", .allStopped, machines: [Machine(name: "default", status: .stopped), Machine(name: "work", status: .stopped)]) { state in
            state.selection = .volumes
        },
        surface("toast", .busy20, select: "work") { state in
            state.toast = "Showing work"
        },
        // machine-ux A2 (T2, M10, M20): where docker commands go, beside the picker; a create in the picker.
        surface("picker-same", .twoRunning, machines: twoRunning) { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            state.pickerPresented = true
        },
        surface("picker-differs", .twoRunning, machines: twoRunning, select: "work") { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
        },
        surface("picker-differs-open", .twoRunning, machines: twoRunning, select: "work") { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            state.pickerPresented = true
        },
        surface("picker-other-app", .busy20) { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "desktop-linux") }
            state.pickerPresented = true
        },
        surface("picker-creating", .busy20) { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            state.operations = [DeskOperation(kind: .create, machine: "work", state: .running, started: Date().addingTimeInterval(-72))]
        },
        // EV2-03, EV2-04: the chip in words beside the page's count ("default ▾ >_ docker · 4 rows"; "● >_ other app · 4 rows").
        surface("chip-same", .twoRunning, machines: twoRunning) { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            state.selection = .containers
        },
        surface("chip-other-app", .busy20) { state in
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "default") }
            state.selection = .containers
        },
        // EV2-05, EV2-06, EV2-08: a Docker page's engine-off state with the shell's blocks (the Machines empty page's caption, engine block,
        // why Create is off; the tool list).
        surface("engine-off-none", .empty, machines: [], select: nil, page: .noMachine) { state in
            state.engine = DefaultEngineFeature.State(capability: .eligible)
            state.selection = .containers
        },
        surface("engine-off-krunkit-missing", .empty, machines: [], select: nil, page: .noMachine) { state in
            state.engine = DefaultEngineFeature.State(capability: .krunkitMissing)
            state.selection = .containers
        },
        surface("engine-off-no-colima", .noColima, machines: [], select: nil, page: .noColima) { state in
            state.selection = .containers
        },
    ]

    static let twoRunning = [
        Machine(name: "default", status: .running, dockerSocket: "~/.colima/default/docker.sock"),
        Machine(name: "work", status: .running, dockerSocket: "~/.colima/work/docker.sock"),
    ]

    static let busyMachines = [
        Machine(name: "default", status: .running, dockerSocket: "~/.colima/default/docker.sock"),
        Machine(name: "work", status: .stopped),
    ]

    static let manyMachines: [Machine] = [
        Machine(name: "integration-tests-with-a-very-long-profile-name-for-arm64", status: .running),
        Machine(name: "default", status: .running),
        Machine(name: "work", status: .stopped),
        Machine(name: "builder", status: .starting),
        Machine(name: "k3s", status: .running, kubernetes: true),
        Machine(name: "legacy-x86", status: .stopped, arch: "x86_64"),
        Machine(name: "broken", status: .error),
        Machine(name: "scratch", status: .stopping),
        Machine(name: "db", status: .running),
        Machine(name: "ci-runner-01", status: .stopped),
        Machine(name: "ci-runner-02", status: .stopped),
        Machine(name: "ci-runner-03", status: .stopped),
        Machine(name: "playground", status: .stopped),
        Machine(name: "incus", status: .stopped, runtime: .incus),
    ]

    static func surface(_ name: String, _ scenario: Scenario, machines: [Machine] = busyMachines, select: String? = "default",
                        page engineOff: EngineOffKind? = nil, _ adjust: @escaping @MainActor @Sendable (inout ShellFeature.State) -> Void) -> SnapshotSurface {
        SnapshotSurface(id: "shell.\(name)", scenario: scenario) {
            var state = ShellFeature.State(machines: machines, load: .loaded)
            state.$selectedMachine.withLock { $0 = select }
            // Shared values are app-wide: each picture sets its own (unknown target unless the surface says).
            state.$dockerTarget.withLock { $0 = nil }
            adjust(&state)
            let engine = EngineState.derive(machines: state.machines, selected: state.selectedMachine, operations: state.operations, now: Date())
            state.$engineState.withLock { $0 = engine }
            let store = Store(initialState: state) { EmptyReducer<ShellFeature.State, ShellFeature.Action>() }
            return AnyView(ShellView(store: store) { item in StandInPage(item: item, machine: state.currentMachine, engineOff: engineOff) }.environment(\.isStaticRender, true))
        }
    }
}

/// The page column in a shell picture: a page that draws the one toolbar row (title, the picker and the docker chip in the subtitle, New)
/// over stand-in rows, or the page's title row for a page that does not.
struct StandInPage: View {
    let item: SidebarItem
    let machine: Machine?
    /// The page's engine-off state instead of its rows (the shell lends it its blocks).
    var engineOff: EngineOffKind?

    var body: some View {
        if let engineOff {
            EngineOffView(kind: engineOff, noun: "containers", idPrefix: item.rawValue)
                .pageToolbar(item.title, subtitle: nil, resource: item.rawValue)
        } else if item == .about {
            // About draws the row with its title only (owner review 1): no subtitle, no buttons, no Open in New Window.
            CastleScroll { rows.padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.m) }
                .pageToolbar(item.title, subtitle: nil, resource: item.rawValue, newItemWindow: false)
        } else if item.ownsToolbar {
            CastleScroll { rows.padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.m) }
                .pageToolbar(item.title, subtitle: "4 rows", resource: item.rawValue, new: {
                    Button {} label: { Image(systemName: "plus") }.buttonStyle(ToolbarIconButtonStyle())
                })
        } else {
            PageFrame(item.title, subtitle: item.followsMachine ? machine.map { "\($0.name) · \($0.status.word.lowercased())" } ?? "No machine" : nil) {
                Button {} label: { Image(systemName: "plus") }.buttonStyle(.castle(.secondary, size: .controlIcon))
            } content: { rows }
        }
    }

    private var rows: some View {
        RowsCard {
            ForEach(0..<4, id: \.self) { index in
                ListRow("\(item.title) row \(index + 1)", subtitle: "The \(item.title) page draws here", symbol: item.symbol)
            }
        }
    }
}
