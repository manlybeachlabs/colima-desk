import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the menu bar launcher (rendered by CastleUIRender): the drawn menu in every state, and the four icons.
public enum MenuBarSurfaces {
    typealias State = MenuBarFeature.State

    private static func machine(_ name: String, _ status: MachineStatus) -> Machine { Machine(name: name, status: status) }

    /// The shared docker target is app-wide: each picture sets its own when it is drawn (nil: unknown).
    /// The panel draws the state as given: no read on appear (the scenario's world would replace the drawn containers).
    private static func panel(_ state: State, target: String? = nil, expanded: Set<String> = []) -> @MainActor @Sendable () -> AnyView {
        {
            let state = state
            state.$dockerTarget.withLock { $0 = target.map { DockerTarget(contextName: $0) } }
            state.$dockerChoice.withLock { $0 = target.flatMap { DockerContextNaming.machine(of: $0) != nil ? $0 : nil } }
            return AnyView(PaletteRoot { MenuBarPanel(store: Store(initialState: state) { EmptyReducer() }, expanded: expanded) })
        }
    }

    // MARK: Containers (T9)

    private static func container(_ name: String, project: String? = nil, ports: [Int] = [], state: ContainerState = .running) -> Container {
        Container(id: "id-\(name)", name: name, image: "nginx:1.27", state: state, status: "Up 2 hours", created: Date(timeIntervalSince1970: 0),
                  ports: ports.map { PortBinding(hostPort: $0, containerPort: $0 == 8443 ? 443 : 80) }, composeProject: project, composeService: project.map { _ in name })
    }
    private static func project(_ name: String, _ services: [String], ports: [String: [Int]] = [:]) -> [Container] {
        services.map { container("\(name)-\($0)-1", project: name, ports: ports[$0] ?? []) }
    }
    /// busy-20's running containers: shop, blog and metrics, and three lone ones.
    static let busyRunning: [Container] = project("shop", ["web", "api", "db", "redis", "worker"], ports: ["web": [8080], "api": [3000]])
        + project("blog", ["wordpress", "mysql", "proxy"], ports: ["wordpress": [8081], "proxy": [8443]])
        + project("metrics", ["prometheus", "grafana", "exporter"], ports: ["prometheus": [9090], "grafana": [3001]])
        + [container("dev-ubuntu"), container("cache", ports: [6380]), container("docs", ports: [8090])]
    private static func loaded(_ machines: [Machine], _ containers: [String: [Container]], pods: [String: Int] = [:]) -> State {
        var state = State(phase: .loaded, machines: machines)
        state.containers = containers
        state.pods = pods
        return state
    }
    private static let oneMachine = [machine("default", .running), machine("work", .stopped)]
    private static let lone = [container("dev-ubuntu"), container("cache", ports: [6380]), container("docs", ports: [8090])]
    private static let manyContainers: [Container] = (1...14).map { container("service-\($0)", ports: $0 % 4 == 0 ? [8000 + $0] : []) }
        + project("payments-integration-tests-of-the-checkout-team", ["api", "db"])

    static let containerSurfaces: [SnapshotSurface] = [
        surface("containers-one-machine", height: 620, loaded(oneMachine, ["default": lone]), target: "colima",
                expanded: ["menubar-container-default-cache"]),
        surface("compose-projects", height: 900, loaded(oneMachine, ["default": busyRunning]), target: "colima",
                expanded: ["menubar-project-default-shop", "menubar-container-default-shop-web-1"]),
        surface("two-machines", height: 800, {
            var state = loaded([machine("default", .running), machine("work", .running)],
                               ["default": busyRunning, "work": [container("work-api", ports: [5000]), container("work-db")]])
            state.machines[0].kubernetes = true
            state.pods = ["default": 6]
            return state
        }(), target: "colima", expanded: ["menubar-machine-default"]),
        surface("nothing-running", height: 520, loaded(oneMachine, ["default": []]), target: "colima", expanded: ["menubar-machine-default"]),
        surface("many", height: 760, loaded(oneMachine, ["default": manyContainers]), target: "colima"),
        surface("updating", height: 560, {
            var state = loaded(oneMachine, ["default": lone])
            state.reading = ["default"]
            return state
        }(), target: "colima"),
        // T7: the chosen machine is stopped: its submenu says docker commands wait for it, with Start.
        surface("docker-waiting", height: 560, loaded([machine("default", .stopped), machine("work", .stopped)], [:]), target: "colima",
                expanded: ["menubar-machine-default"]),
        surface("stop-question", height: 560, {
            var state = loaded(oneMachine, ["default": busyRunning])
            state.stopQuestion = "default"
            return state
        }(), target: "colima"),
    ]

    private static let running = [machine("default", .running), machine("work", .stopped)]
    private static let many = (1...11).map { machine($0 == 3 ? "a-very-long-machine-name-for-the-integration-tests-of-the-payments-team" : "machine-\($0)", $0 % 3 == 0 ? .running : .stopped) }

    private static func surface(_ id: String, height: Double = 460, _ state: State, target: String? = nil, expanded: Set<String> = []) -> SnapshotSurface {
        SnapshotSurface(id: "menubar.\(id)", scenario: .busy20, width: 400, height: height, make: panel(state, target: target, expanded: expanded))
    }

    public static let surfaces: [SnapshotSurface] = [
        surface("loading", height: 340, State(phase: .loading)),
        surface("list", height: 380, State(phase: .loaded, machines: running)),
        surface("changing", height: 380, State(phase: .loaded, machines: [machine("default", .running), machine("work", .starting)], busy: ["work"])),
        surface("empty", height: 340, State(phase: .loaded)),
        surface("not-installed", height: 340, State(phase: .failed(.colimaNotInstalled))),
        surface("error", height: 380, State(phase: .failed(DeskError(.commandFailed, "Colima could not list the machines", recovery: "Try again")))),
        surface("action-failed", height: 420, State(phase: .loaded, machines: running, problems: ["work": "Colima could not start work"])),
        surface("machine-error", height: 380, State(phase: .loaded, machines: [machine("default", .error), machine("work", .stopped)])),
        surface("many-and-long", height: 760, State(phase: .loaded, machines: many)),
        // machine-ux A2: docker's machine marked (">_" and the checked "Use for docker commands"), a create running, the first machine offered.
        surface("context", height: 560, State(phase: .loaded, machines: [machine("default", .running), machine("work", .running), machine("old", .stopped)]),
                target: "colima", expanded: ["menubar-machine-work"]),
        // T8: docker pointing at another app names no app: no machine is marked.
        surface("context-other", height: 460, State(phase: .loaded, machines: [machine("default", .running), machine("work", .stopped)]), target: "desktop-linux"),
        surface("creating", height: 380, {
            var state = State(phase: .loaded, machines: [machine("default", .running)])
            state.operations = [DeskOperation(kind: .create, machine: "work", state: .running, started: Date().addingTimeInterval(-72))]
            return state
        }(), target: "colima"),
        surface("creating-first", height: 340, {
            var state = State(phase: .loaded)
            state.operations = [DeskOperation(kind: .create, machine: "default", state: .running, started: Date().addingTimeInterval(-72))]
            return state
        }()),
        SnapshotSurface(id: "menubar.quit-question", scenario: .busy20, width: 520, height: 480, make: panel(State(phase: .loaded, machines: running, quitQuestion: true))),
        // menubar-S36: both boxes ticked (Quit saves "Stop the machines"), and the stopping state a saved "Stop the machines" opens on.
        SnapshotSurface(id: "menubar.quit-question-remember", scenario: .busy20, width: 520, height: 480, make: panel({
            var state = State(phase: .loaded, machines: running, quitQuestion: true)
            state.stopOnQuit = true
            state.rememberQuit = true
            return state
        }())),
        SnapshotSurface(id: "menubar.quit-question-saved-stop", scenario: .busy20, width: 520, height: 480, make: panel({
            var state = State(phase: .loaded, machines: running, quitQuestion: true)
            state.stopOnQuit = true
            state.quitStopping = true
            return state
        }())),
    ] + containerSurfaces + [
        SnapshotSurface(id: "menubar.icons", scenario: .busy20, width: 360, height: 120) {
            AnyView(PaletteRoot { IconsBoard() })
        },
    ]
}

/// The four icons side by side (running, changing in two frames, stopped, error), each larger than in the menu bar.
struct IconsBoard: View {
    @Environment(\.palette) private var p
    var body: some View {
        HStack(spacing: CastleSpace.xl) {
            ForEach([(IconState.running, 0), (.changing, 2), (.stopped, 0), (.error, 0)], id: \.0) { state, frame in
                VStack(spacing: CastleSpace.s) {
                    Image(nsImage: StatusIcon.image(for: state, frame: frame)).renderingMode(.template).foregroundStyle(p.text).scaleEffect(2)
                        .frame(width: 48, height: 40)
                    Text(state.rawValue).font(.castle(.caption)).foregroundStyle(p.text2)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityIdentifier("menubar-icons")
    }
}
