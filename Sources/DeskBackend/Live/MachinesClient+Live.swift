import DeskEngine
import DeskKit
import Foundation

extension MachinesClient {
    /// The live MachinesClient: reads go to Colima (and fill the store); start, stop, restart, create, edit and delete run in the
    /// operation queue with Colima's progress lines; engine facts come from the machine's Docker socket.
    public static func live(backend: Backend) -> Self {
        MachinesClient(
            list: { try await backend.refreshMachines() },
            details: { name in
                let name = canonical(name)
                let colima = try await backend.colimaPort()
                let machines = try await backend.refreshMachines()
                guard machines.contains(where: { $0.name == name }) else { throw DeskError.machineNotFound(name) }
                let machine = try await deskErrors { try await colima.status(name) }
                await backend.store.setMachine(machine)
                return machine
            },
            config: { name in
                let name = canonical(name)
                let colima = try await backend.colimaPort()
                _ = try await backend.machine(name)
                return try await deskErrors { try await colima.config(name) }
            },
            start: { name in
                let name = canonical(name)
                let kubernetes = (try? await backend.machine(name))?.kubernetes ?? false
                let activate = await backend.activates(name)
                try await backend.machineOperation(.start, name) { colima, report in
                    report.plan(.plan(.start, kubernetes: kubernetes))
                    try await colima.start(name, activate: activate, progress: report.colimaLine)
                    if activate { await backend.ensureCurrent(name, report: report) }
                }
            },
            stop: { name in
                let name = canonical(name)
                try await backend.machineOperation(.stop, name) { colima, report in
                    try await colima.stop(name, force: false, progress: report.colimaLine)
                    await backend.keepChosenContext(name, report: report)
                }
            },
            forceStop: { name in
                let name = canonical(name)
                try await backend.machineOperation(.stop, name) { colima, report in
                    try await colima.stop(name, force: true, progress: report.colimaLine)
                    await backend.keepChosenContext(name, report: report)
                }
            },
            restart: { name in
                let name = canonical(name)
                let kubernetes = (try? await backend.machine(name))?.kubernetes ?? false
                let activate = await backend.activates(name)
                try await backend.machineOperation(.restart, name) { colima, report in
                    report.plan(.plan(.restart, kubernetes: kubernetes))
                    try await colima.restart(name, activate: activate, progress: report.colimaLine)
                    if activate { await backend.ensureCurrent(name, report: report) }
                }
            },
            create: { config in
                try validate(config, isNew: true)
                // The file system ignores case: `Default` would write into the config of `default`.
                let listed = try await backend.refreshMachines()
                if listed.contains(where: { $0.name.lowercased() == config.name.lowercased() }) {
                    throw DeskError(.machineExists, "A machine named \(config.name) already exists", recovery: "Choose another name")
                }
                try await backend.machineOperation(.create, config.name) { colima, report in
                    report.plan(.plan(.create, kubernetes: config.kubernetes, activate: config.activate))
                    // The download amount: the newest file growing in Colima's cache (read only), while the create runs.
                    let watch = ColimaImageCache.folder().map { folder in Task { await ColimaImageCache.watch(folder, report: { report.downloaded($0) }, stalled: { report.unpacking() }) } }
                    defer { watch?.cancel() }
                    try await colima.start(config: config, progress: report.colimaLine)
                    // "Use this machine for docker commands" checked: the person's choice (T7).
                    if config.activate {
                        await backend.system?.setDockerChoice(DockerContextNaming.contextName(of: config.name))
                        await backend.ensureCurrent(config.name, report: report)
                    }
                }
            },
            edit: { asked in
                try validate(asked)
                // An edit restarts the machine: the chosen one activates again, every other keeps docker where it is (T7, D-018).
                var activated = asked
                activated.activate = await backend.activates(asked.name)
                let config = activated
                let wasOn = (try? await backend.machine(config.name))?.kubernetes ?? config.kubernetes
                try await backend.machineOperation(.edit, config.name) { colima, report in
                    report.plan(.plan(.edit, kubernetes: config.kubernetes, turningKubernetesOn: config.kubernetes && !wasOn))
                    if config.kubernetes != wasOn { report.purpose(config.kubernetes ? .kubernetesOn : .kubernetesOff) }
                    // Turning Kubernetes on: Colima downloads k3s into its cache the first time and prints no amount; measure the files
                    // growing there (read only), counted only while the Kubernetes download step runs (T3).
                    let watch = config.kubernetes && !wasOn
                        ? ColimaImageCache.folder().map { folder in
                            Task { await ColimaImageCache.watch(folder, expectedBytes: KubernetesDownload.expectedBytes, total: true, report: { report.downloaded($0) }) }
                        } : nil
                    defer { watch?.cancel() }
                    try await colima.start(config: config, progress: report.colimaLine)
                    if config.activate { await backend.ensureCurrent(config.name, report: report) }
                }
            },
            delete: { name, withData in
                let name = canonical(name)
                try await backend.machineOperation(.delete, name) { colima, report in
                    try await colima.delete(name, withData: withData, progress: report.colimaLine)
                    // The chosen machine is gone: the choice goes with it (docker uses its default context again).
                    if await backend.activates(name) {
                        await backend.system?.setDockerChoice(nil)
                        report.line("docker commands → not Colima (\(name) deleted)")
                    }
                }
            },
            usage: { name in
                let name = canonical(name)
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
            },
            logs: { name in
                // Read only, the folders the app's environment gives Colima (a private home on runs).
                ColimaLogFiles.read(profile: canonical(name))
            },
            process: { name in
                // Read only: the host agent's pid file in the folders the app's environment gives Colima, then its CPU time and memory.
                try LimaHostAgent.sample(profile: canonical(name))
            }
        )
    }

    /// Colima reads `colima` as the `default` machine and `colima-<x>` as `<x>`.
    static func canonical(_ name: String) -> String {
        if name == "colima" { return "default" }
        if name.hasPrefix("colima-"), name.count > "colima-".count { return String(name.dropFirst("colima-".count)) }
        return name
    }

    static func isAlias(_ name: String) -> Bool { canonical(name) != name }

    /// The rules of a machine name and sizes, in plain words, before Colima sees them.
    static func validate(_ config: MachineConfig, isNew: Bool = false) throws(DeskError) {
        // A new machine follows the sheet's rule (lower case letters, digits, dashes); an existing machine keeps whatever name it has.
        let allowed = isNew ? CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyz0123456789-")
            : CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_."))
        guard !config.name.isEmpty, config.name.unicodeScalars.allSatisfy(allowed.contains), config.name.first != "-" else {
            throw DeskError(.invalidInput, isNew ? "A machine name has lower case letters, digits and dashes"
                                                 : "A machine name has letters, digits, dashes, dots and underscores",
                            recovery: "Choose another name")
        }
        guard !isAlias(config.name) else {
            throw DeskError(.invalidInput, "\"colima\" and names starting with \"colima-\" mean other machines to Colima",
                            recovery: "Choose another name")
        }
        guard config.cpus >= 1, config.memoryGiB > 0, config.diskGiB >= 1 else {
            throw DeskError(.invalidInput, "CPUs, memory and disk must be at least 1")
        }
    }
}
