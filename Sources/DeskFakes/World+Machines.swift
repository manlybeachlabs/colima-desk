import DeskKit
import Foundation

// Machines: list, lifecycle with progress lines like Colima 0.10.3's, create, edit, delete, usage.
extension World {
    func listMachines() throws -> [Machine] {
        try checkColima()
        return machines.map(\.machine)
    }

    func machineDetails(_ name: String) throws -> Machine {
        machines[try index(of: name)].machine
    }

    func machineConfig(_ name: String) throws -> MachineConfig {
        machines[try index(of: name)].config
    }

    func setStatus(_ name: String, _ status: MachineStatus) {
        guard let index = machines.firstIndex(where: { $0.machine.name == name }) else { return }
        machines[index].machine.status = status
        machines[index].machine.dockerSocket = status == .running && machines[index].machine.runtime == .docker ? World.socketPath(name) : nil
    }

    func startMachine(_ name: String, kind: DeskOperation.Kind = .start) async throws {
        let index = try index(of: name)
        if machines[index].machine.status == .running { return }
        guard !machines[index].machine.status.isBusy else { throw DeskError(.invalidInput, "Machine \(name) is busy", recovery: "Wait for it to finish") }
        let op = beginOperation(kind, machine: name)
        setStatus(name, .starting)
        try await runMachineSteps(op, name: name, kind: kind)   // World+MachineUX: steps and lines as the live queue reads them (D-038)
        setStatus(name, .running)
        let context = World.dockerContext(of: name)
        if !dockerContexts.contains(where: { $0.name == context.name }) {
            dockerContexts.append(context)
            dockerContexts.sort { $0.name < $1.name }   // `docker context ls` lists by name
        }
        if dockerChoice == context.name { setCurrentDocker(context.name) }   // the chosen machine activates (T7)
        finishOperation(op)
    }

    func stopMachine(_ name: String) async throws {
        let index = try index(of: name)
        if machines[index].machine.status == .stopped { return }
        let op = beginOperation(.stop, machine: name)
        setStatus(name, .stopping)
        for line in ["stopping colima [profile=\(name)]", "stopping ...", "done"] {
            await pause()
            progress(op, "INFO[0000] \(line)")
        }
        setStatus(name, .stopped)
        let context = World.dockerContext(of: name)
        let wasCurrent = dockerContexts.contains { $0.name == context.name && $0.isCurrent }
        dockerContexts.removeAll { $0.name == context.name }   // as real Colima: the context goes with the stop
        if wasCurrent { setCurrentDocker("default") }           // docker context rm --force: docker uses default
        if dockerChoice == context.name { restoreContext(name) } // the app keeps the chosen machine's context (T7)
        if let i = machines.firstIndex(where: { $0.machine.name == name }) {
            for c in machines[i].containers.indices where machines[i].containers[c].state.isRunning {
                machines[i].containers[c].state = .exited
                machines[i].containers[c].status = "Exited (0) Less than a second ago"
            }
        }
        finishOperation(op)
    }

    func restartMachine(_ name: String) async throws {
        try await stopMachine(name)
        try await startMachine(name, kind: .restart)
    }

    func createMachine(_ config: MachineConfig) async throws {
        try checkColima()
        guard !config.name.isEmpty, config.name.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }) else {
            throw DeskError(.invalidInput, "A machine name has letters, digits, - and _ only")
        }
        guard !machines.contains(where: { $0.machine.name == config.name }) else {
            throw DeskError(.machineExists, "A machine named \(config.name) exists", recovery: "Choose another name")
        }
        if config.vmType == .krunkit, engineCapability.missing == .krunkit {
            throw DeskError(.commandFailed, "krunkit not found in PATH", recovery: "Install Krunkit (brew install krunkit) or use Apple Virtualization")
        }
        if config.vmType == .krunkit, config.mountType != .sshfs {
            throw DeskError(.commandFailed, "field `mountType` must be `virtiofs` or `reverse-sshfs` for krunkit driver, got `9p`")
        }
        let machine = Machine(name: config.name, status: .stopped, arch: config.arch == .x86_64 ? "x86_64" : "aarch64", cpus: config.cpus,
                              memoryBytes: Int64(config.memoryGiB * Double(1 << 30)), diskBytes: Int64(config.diskGiB) << 30, runtime: config.runtime,
                              vmType: config.vmType, mountType: config.mountType, kubernetes: config.kubernetes,
                              address: config.networkAddress ? "192.168.106.\(machines.count + 2)" : nil)
        var fake = FakeMachine(machine: machine, config: config)
        fake.networks = World.busyNetworks([])
        machines.append(fake)
        try await startMachine(config.name, kind: .create)
    }

    func editMachine(_ config: MachineConfig) async throws {
        let index = try index(of: config.name)
        let wasRunning = machines[index].machine.status == .running
        machines[index].config = config
        machines[index].machine.cpus = config.cpus
        machines[index].machine.memoryBytes = Int64(config.memoryGiB * Double(1 << 30))
        machines[index].machine.diskBytes = Int64(config.diskGiB) << 30
        machines[index].machine.kubernetes = config.kubernetes
        machines[index].machine.mountType = config.mountType
        if wasRunning { try await stopMachine(config.name) }
        try await startMachine(config.name, kind: .edit)
    }

    func deleteMachine(_ name: String, withData: Bool) async throws {
        _ = try index(of: name)
        let op = beginOperation(.delete, machine: name, subject: withData ? "with data" : nil)
        for line in ["deleting colima [profile=\(name)]", withData ? "deleting container data ..." : "keeping container data", "done"] {
            await pause()
            progress(op, "INFO[0000] \(line)")
        }
        machines.removeAll { $0.machine.name == name }
        finishOperation(op)
    }

    func machineUsage(_ name: String) throws -> VMUsage {
        let index = try running(name)
        let machine = machines[index].machine
        let load = Double(machines[index].containers.filter { $0.state.isRunning }.count)
        return VMUsage(cpuPercent: min(95, 3 + load * 2.5), memoryUsedBytes: min(machine.memoryBytes, Int64(600 + load * 180) << 20),
                       memoryTotalBytes: machine.memoryBytes, diskUsedBytes: machine.diskBytes / 5, diskTotalBytes: machine.diskBytes, uptimeSeconds: 7_380)
    }

    /// The machine's process on the Mac: CPU time grows with the running containers (about 4 % plus 3 % each), memory a little above the VM's use.
    func machineProcess(_ name: String) throws -> MachineProcessSample {
        let index = try running(name)
        let load = Double(machines[index].containers.filter { $0.state.isRunning }.count)
        let wall = DispatchTime.now().uptimeNanoseconds
        let share = (4 + load * 3) / 100
        let memory = min(machines[index].machine.memoryBytes, Int64(600 + load * 180) << 20) + (220 << 20)
        return MachineProcessSample(pid: 4242 + Int32(index), cpuTimeNanos: UInt64(Double(wall) * share), memoryBytes: memory, wallNanos: wall)
    }

    func engineInfo(_ name: String) throws -> EngineInfo {
        let index = try running(name)
        let m = machines[index]
        return EngineInfo(version: "28.4.0", apiVersion: "1.51", os: "Ubuntu 24.04.3 LTS", kernel: "6.8.0-79-generic",
                          containers: m.containers.count, running: m.containers.filter { $0.state.isRunning }.count, images: m.images.count)
    }

    func diskUsage(_ name: String) throws -> DiskUsage {
        let index = try running(name)
        let m = machines[index]
        let images = m.images.reduce(Int64(0)) { $0 + $1.sizeBytes }
        let volumes = m.volumes.reduce(Int64(0)) { $0 + ($1.sizeBytes ?? 0) }
        let unused = m.images.filter { $0.containers == 0 }.reduce(Int64(0)) { $0 + $1.sizeBytes }
        return DiskUsage(imagesBytes: images, containersBytes: Int64(m.containers.count) << 20, volumesBytes: volumes, buildCacheBytes: 0, reclaimableBytes: unused)
    }
}

extension MachinesClient {
    public static func fake(_ world: World) -> Self {
        MachinesClient(
            list: { try await world.listMachines() },
            details: { try await world.machineDetails($0) },
            config: { try await world.machineConfig($0) },
            start: { try await world.startMachine($0) },
            stop: { try await world.stopMachine($0) },
            forceStop: { try await world.stopMachine($0) },
            restart: { try await world.restartMachine($0) },
            create: { try await world.createMachine($0) },
            edit: { try await world.editMachine($0) },
            delete: { try await world.deleteMachine($0, withData: $1) },
            usage: { try await world.machineUsage($0) },
            version: {
                try await world.checkColima()
                return "0.10.3"
            },
            engineInfo: { try await world.engineInfo($0) },
            diskUsage: { try await world.diskUsage($0) },
            logs: { name in
                _ = try await world.machineDetails(name)
                return MachineLog.samples(name)
            },
            process: { try await world.machineProcess($0) }
        )
    }
}
