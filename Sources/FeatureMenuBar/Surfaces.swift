import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the menu bar launcher (rendered by CastleUIRender): the drawn menu in every state, and the four icons.
public enum MenuBarSurfaces {
    typealias State = MenuBarFeature.State

    private static func machine(_ name: String, _ status: MachineStatus) -> Machine { Machine(name: name, status: status) }

    private static func panel(_ state: State) -> @MainActor @Sendable () -> AnyView {
        { AnyView(PaletteRoot { MenuBarPanel(store: Store(initialState: state) { MenuBarFeature() }) }) }
    }

    private static let running = [machine("default", .running), machine("work", .stopped)]
    private static let many = (1...11).map { machine($0 == 3 ? "a-very-long-machine-name-for-the-integration-tests-of-the-payments-team" : "machine-\($0)", $0 % 3 == 0 ? .running : .stopped) }

    private static func surface(_ id: String, height: Double = 460, _ state: State) -> SnapshotSurface {
        SnapshotSurface(id: "menubar.\(id)", scenario: .busy20, width: 380, height: height, make: panel(state))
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
        surface("many-and-long", height: 640, State(phase: .loaded, machines: many)),
        // machine-ux A2: docker's machine marked, the Context submenu drawn, a create running, the first machine offered.
        surface("context", height: 460, {
            var state = State(phase: .loaded, machines: [machine("default", .running), machine("work", .running), machine("old", .stopped)])
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "colima") }
            return state
        }()),
        surface("context-other", height: 460, {
            var state = State(phase: .loaded, machines: [machine("default", .running), machine("work", .stopped)])
            state.$dockerTarget.withLock { $0 = DockerTarget(contextName: "desktop-linux") }
            return state
        }()),
        surface("creating", height: 380, {
            var state = State(phase: .loaded, machines: [machine("default", .running)])
            state.operations = [DeskOperation(kind: .create, machine: "work", state: .running, started: Date().addingTimeInterval(-72))]
            return state
        }()),
        surface("creating-first", height: 340, {
            var state = State(phase: .loaded)
            state.operations = [DeskOperation(kind: .create, machine: "default", state: .running, started: Date().addingTimeInterval(-72))]
            return state
        }()),
        SnapshotSurface(id: "menubar.quit-question", scenario: .busy20, width: 520, height: 480, make: panel(State(phase: .loaded, machines: running, quitQuestion: true))),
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
