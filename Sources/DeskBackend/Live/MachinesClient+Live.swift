import DeskKit
import Foundation

extension MachinesClient {
    /// The live MachinesClient: reads go to Colima (and fill the store); start, stop, restart, create, edit and delete run in the
    /// operation queue with Colima's progress lines; engine facts come from the machine's Docker socket.
    public static func live(backend: Backend) -> Self {
        MachinesClient(
            list: { try await backend.refreshMachines() },
            details: { name in
                let colima = try await backend.colimaPort()
                let machines = try await backend.refreshMachines()
                guard machines.contains(where: { $0.name == name }) else { throw DeskError.machineNotFound(name) }
                let machine = try await deskErrors { try await colima.status(name) }
                await backend.store.setMachine(machine)
                return machine
            },
            config: { name in
                let colima = try await backend.colimaPort()
                _ = try await backend.machine(name)
                return try await deskErrors { try await colima.config(name) }
            },
            start: { name in
                try await backend.machineOperation(.start, name) { colima, report in try await colima.start(name, progress: report.progressLine) }
            },
            stop: { name in
                try await backend.machineOperation(.stop, name) { colima, report in
                    try await colima.stop(name, force: false, progress: report.progressLine)
                }
            },
            restart: { name in
                try await backend.machineOperation(.restart, name) { colima, report in try await colima.restart(name, progress: report.progressLine) }
            },
            create: { config in
                try validate(config)
                try await backend.machineOperation(.create, config.name) { colima, report in
                    try await colima.start(config: config, progress: report.progressLine)
                }
            },
            edit: { config in
                try validate(config)
                try await backend.machineOperation(.edit, config.name) { colima, report in
                    try await colima.start(config: config, progress: report.progressLine)
                }
            },
            delete: { name, withData in
                try await backend.machineOperation(.delete, name) { colima, report in
                    try await colima.delete(name, withData: withData, progress: report.progressLine)
                }
            },
            usage: { name in
                let colima = try await backend.colimaPort()
                let machine = try await backend.machine(name)
                guard machine.status == .running else { throw DeskError.machineNotRunning(name) }
                return try await deskErrors { try await colima.usage(name) }
            },
            version: {
                let colima = try await backend.colimaPort()
                return try await deskErrors { try await colima.version() }
            },
            engineInfo: { name in
                let port = try await backend.dockerPort(name)
                return try await deskErrors { try await port.info() }
            },
            diskUsage: { name in
                let port = try await backend.dockerPort(name)
                return try await deskErrors { try await port.diskUsage() }
            }
        )
    }

    /// The rules of a machine name and sizes, in plain words, before Colima sees them.
    static func validate(_ config: MachineConfig) throws(DeskError) {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_."))
        guard !config.name.isEmpty, config.name.unicodeScalars.allSatisfy(allowed.contains), config.name.first != "-" else {
            throw DeskError(.invalidInput, "A machine name has letters, digits, dashes, dots and underscores", recovery: "Choose another name")
        }
        guard config.cpus >= 1, config.memoryGiB > 0, config.diskGiB >= 1 else {
            throw DeskError(.invalidInput, "CPUs, memory and disk must be at least 1")
        }
    }
}
