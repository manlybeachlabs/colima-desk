import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The snapshot surfaces of the Networks page (rendered by CastleUIRender), one per state.
/// Each surface starts from a loaded state, so nothing is fetched while it is drawn.
public enum NetworksSurfaces {
    static let created = Date(timeIntervalSince1970: 1_780_000_000)

    static func network(_ name: String, driver: String = "bridge", subnet: String? = nil, gateway: String? = nil, containers: [String] = [], labels: [String: String] = [:]) -> Network {
        Network(id: String(name.utf8.map { String(format: "%02x", $0) }.joined().padding(toLength: 64, withPad: "a1", startingAt: 0)), name: name, driver: driver,
                subnet: subnet, gateway: gateway, containers: containers, created: created, labels: labels)
    }

    /// The four networks of the busy-20 world.
    static let busy: [Network] = [
        network("bridge", subnet: "172.17.0.0/16", gateway: "172.17.0.1", containers: ["redis", "scratch", "adminer"]),
        network("host", driver: "host"),
        network("none", driver: "null"),
        network("shop_default", subnet: "172.18.0.0/16", gateway: "172.18.0.1", containers: ["shop-web-1", "shop-api-1", "shop-db-1", "shop-cache-1", "shop-worker-1", "shop-mail-1"],
                labels: ["com.docker.compose.project": "shop", "com.docker.compose.network": "default"]),
    ]

    static let withUnused: [Network] = busy + [network("backup_net", subnet: "172.30.0.0/16", gateway: "172.30.0.1"), network("scratch_net", subnet: "172.31.0.0/16", gateway: "172.31.0.1")]

    static let longNames: [Network] = busy + [
        network("a_remarkably_long_network_name_created_by_a_generator_for_the_integration_suite_2026_12_05", subnet: "10.200.128.0/17", gateway: "10.200.128.1",
                containers: ["integration-suite-service-with-a-very-long-container-name-number-one-1", "b"]),
        network("macvlan_office_lan", driver: "macvlan", subnet: "192.168.100.0/24", gateway: "192.168.100.1"),
    ]

    static let many: [Network] = busy + (1...60).map { network("project\($0)_default", subnet: "172.\(18 + $0 % 200).\($0).0/24", gateway: "172.\(18 + $0 % 200).\($0).1", containers: $0 % 3 == 0 ? [] : ["project\($0)-web-1"]) }

    @MainActor
    static func page(_ networks: [Network], scenario: Scenario = .busy20, selected: String? = nil, phase: NetworksFeature.State.Phase = .loaded, machine: String? = "default",
                     engine: EngineState? = nil, filter: String = "", edit: (inout NetworksFeature.State) -> Void = { _ in }) -> AnyView {
        var state = NetworksFeature.State(phase: phase, networks: networks, loadedMachine: machine, selection: networks.first { $0.name == selected }?.id, filter: filter)
        state.$machine.withLock { $0 = machine }
        state.$engine.withLock { $0 = engine ?? .running(machine: machine ?? "default") }
        edit(&state)
        let store = Store(initialState: state) { NetworksFeature() } withDependencies: {
            $0.networksClient.list = { _ in try await Task.sleep(for: .seconds(3600)); return [] }
        }
        return AnyView(PaletteRoot { NetworksView(store: store) }.environment(\.isStaticRender, true))
    }

    @MainActor
    static func sheet(_ state: CreateNetworkFeature.State) -> AnyView {
        let store = Store(initialState: state) { CreateNetworkFeature() }
        return AnyView(PaletteRoot { CreateNetworkSheet(store: store) }.environment(\.isStaticRender, true))
    }

    /// The engine states every Docker page draws (`<page>.engine-off.<name>`).
    static let engineOff: [(name: String, state: EngineState, scenario: Scenario)] = {
        let start = Date(timeIntervalSince1970: 1_780_000_000)
        var op = DeskOperation(kind: .start, machine: "default", state: .running, started: start)
        op.steps = [OperationStep(step: .vm, status: .done, started: start, finished: start + 5), OperationStep(step: .docker, status: .running, started: start + 5)]
        var failed = DeskOperation(kind: .start, machine: "default", state: .failed, started: start)
        failed.error = DeskError(.commandFailed, "The virtual machine could not start: not enough free disk space")
        return [
            ("stopped", .stopped(machine: "default", otherRunning: nil), .allStopped),
            ("stopped-other", .stopped(machine: "default", otherRunning: "work"), .allStopped),
            ("starting", .starting(machine: "default", progress: OperationProgress(op, now: start + 12)), .allStopped),
            ("none", .noMachine, .empty),
            ("no-colima", .noColima, .empty),
            ("failed", .startFailed(machine: "default", progress: OperationProgress(failed, now: start + 30)), .allStopped),
        ]
    }()

    public static let surfaces: [SnapshotSurface] = [
        SnapshotSurface(id: "networks.list") { page(busy) },
        SnapshotSurface(id: "networks.selected") { page(busy, selected: "shop_default") },
        SnapshotSurface(id: "networks.selected-no-containers") { page(withUnused, selected: "backup_net") },
        SnapshotSurface(id: "networks.selected-builtin") { page(busy, selected: "bridge") },
        SnapshotSurface(id: "networks.loading", scenario: .busy20) { page([], phase: .loading, machine: nil) },
        SnapshotSurface(id: "networks.empty-list", scenario: .busy20) { page([]) },
        SnapshotSurface(id: "networks.error", scenario: .error) { page([], phase: .failed(DeskError(.dockerUnreachable, "Docker is not answering on this machine", recovery: "Check that the machine is running"))) },
        SnapshotSurface(id: "networks.long-names") { page(longNames, selected: "a_remarkably_long_network_name_created_by_a_generator_for_the_integration_suite_2026_12_05") },
        SnapshotSurface(id: "networks.many-rows") { page(many) },
        SnapshotSurface(id: "networks.filtered") { page(many, filter: "project1") },
        SnapshotSurface(id: "networks.filter-no-match") { page(busy, filter: "zzz") },
        SnapshotSurface(id: "networks.notice") { page(busy, selected: "shop_default") { $0.notice = DeskError(.inUse, "Network shop_default has containers attached", recovery: "Stop or disconnect them first") } },
        SnapshotSurface(id: "networks.delete-confirm") { page(withUnused, selected: "backup_net") { $0.confirmingDelete = $0.selection } },
        SnapshotSurface(id: "networks.prune-confirm") { page(withUnused) { $0.confirmingPrune = true } },
        SnapshotSurface(id: "networks.toast") { page(withUnused) { $0.toast = "Removed 2 networks" } },
        SnapshotSurface(id: "networks.create-sheet", width: 480, height: 380) { sheet(.init(machine: "default", takenNames: busy.map(\.name))) },
        SnapshotSurface(id: "networks.create-sheet-problem", width: 480, height: 380) { sheet(.init(machine: "default", takenNames: busy.map(\.name), name: "shop_default")) },
        SnapshotSurface(id: "networks.create-sheet-failed", width: 480, height: 440) {
            sheet(.init(machine: "default", name: "backend", driverIndex: 1, failure: DeskError(.commandFailed, "The engine refused the network", recovery: "Try another subnet")))
        },
    ] + engineOff.map { item in
        SnapshotSurface(id: "networks.engine-off.\(item.name)", scenario: item.scenario) { page(busy, engine: item.state) }
    }
}
