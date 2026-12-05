import DeskKit
import Foundation

/// Fixed states of the page for snapshots and tests (an offscreen render runs no effects, so the surfaces start from these).
enum MonitorFixtures {
    static let machines: [Machine] = [
        Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: "/tmp/colima/default/docker.sock"),
        Machine(name: "work", status: .stopped, cpus: 2, memoryBytes: 4 << 30, diskBytes: 60 << 30),
    ]

    static func containerRows(_ names: [String]) -> [MonitorContainerRow] {
        names.enumerated().map { index, name in
            let seed = Double(name.utf8.reduce(0) { $0 + Int($1) } % 40)
            return MonitorContainerRow(
                id: String(format: "%064x", index + 1), name: name,
                figures: MonitorFigures(cpu: seed / 4 + Double(index % 3), memoryBytes: Int64(40 + seed * 6) << 20, memoryLimitBytes: 8 << 30,
                                        networkBytesPerSecond: 3_072 * (1 + Double(index % 5)), diskBytesPerSecond: index % 4 == 0 ? 220_000 : 0))
        }
    }

    static let names = [
        "shop-web-1", "shop-api-1", "shop-db-1", "shop-cache-1", "shop-worker-1", "shop-queue-1", "blog-web-1", "blog-db-1", "blog-cache-1", "blog-search-1",
        "metrics-prometheus-1", "metrics-grafana-1", "metrics-alertmanager-1", "metrics-node-exporter-1", "redis", "postgres", "nginx", "mailhog", "minio", "traefik",
    ]

    static func machineRow(_ machine: Machine, containers: [MonitorContainerRow]) -> MonitorMachineRow {
        let net = containers.reduce(0) { $0 + $1.figures.networkBytesPerSecond }
        let disk = containers.reduce(0) { $0 + $1.figures.diskBytesPerSecond }
        return MonitorMachineRow(
            machine: machine,
            figures: MonitorFigures(cpu: 23.4, memoryBytes: 3_200 << 20, memoryLimitBytes: machine.memoryBytes, networkBytesPerSecond: net, diskBytesPerSecond: disk),
            containers: containers)
    }

    /// busy-20: default runs 20 containers, work is stopped.
    static func busy() -> MonitorFeature.State {
        var state = MonitorFeature.State()
        state.phase = .loaded
        state.machines = [machineRow(machines[0], containers: containerRows(names)), MonitorMachineRow(machine: machines[1])]
        return state
    }

    static func selected() -> MonitorFeature.State {
        var state = busy()
        state.selection = MonitorRowID.container(machine: "default", id: state.machines[0].containers[2].id)
        return state
    }

    static func sorted() -> MonitorFeature.State {
        var state = selected()
        state.sort = MonitorSort(column: .cpu, ascending: false)
        return state
    }

    static func folded() -> MonitorFeature.State {
        var state = busy()
        state.folded = ["default"]
        state.selection = MonitorRowID.machine("default")
        return state
    }

    static func paused() -> MonitorFeature.State {
        var state = busy()
        state.paused = true
        return state
    }

    static func allStopped() -> MonitorFeature.State {
        var state = MonitorFeature.State()
        state.phase = .loaded
        state.machines = [MonitorMachineRow(machine: machines[0].with(status: .stopped)), MonitorMachineRow(machine: machines[1])]
        return state
    }

    static func empty() -> MonitorFeature.State {
        var state = MonitorFeature.State()
        state.phase = .loaded
        return state
    }

    static func failed() -> MonitorFeature.State {
        var state = MonitorFeature.State()
        state.phase = .failed(DeskError(.commandFailed, "Colima did not answer", recovery: "Check that Colima runs, then try again"))
        return state
    }

    static func longNames() -> MonitorFeature.State {
        var state = busy()
        let long = ["a-container-with-a-very-long-name-that-goes-on-and-on-for-a-whole-line-and-more-1", "short"]
        state.machines[0].containers = containerRows(long + Array(names.prefix(4)))
        state.machines[1] = MonitorMachineRow(machine: Machine(name: "a-machine-profile-with-an-unusually-long-name-for-the-table", status: .stopped))
        return state
    }

    static func many() -> MonitorFeature.State {
        var state = busy()
        state.machines[0].containers = containerRows((1...200).map { "service-\($0)-app-1" })
        return state
    }
}

extension Machine {
    func with(status: MachineStatus) -> Machine {
        var copy = self
        copy.status = status
        return copy
    }
}
