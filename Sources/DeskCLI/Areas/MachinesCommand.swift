import ArgumentParser
import DeskKit
import Foundation

/// `cdesk machines`: Colima machines: list, status, start, stop, restart, create, edit, delete, usage, ssh.
@available(macOS 26, *)
public struct MachinesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "machines",
        abstract: "Colima machines: list, status, start, stop, restart, create, edit, delete, usage, ssh.",
        subcommands: [
            MachinesList.self, MachinesStatus.self, MachinesStart.self, MachinesStop.self, MachinesRestart.self,
            MachinesCreate.self, MachinesEdit.self, MachinesDelete.self, MachinesUsage.self, MachinesSSH.self,
        ]
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        print(Self.helpMessage())
    }
}

extension VMType: ExpressibleByArgument {}
extension ContainerRuntime: ExpressibleByArgument {}
extension MachineArch: ExpressibleByArgument {}
extension MountType: ExpressibleByArgument {}
extension PortForwarder: ExpressibleByArgument {}

/// What a lifecycle command printed, for `--json`.
struct MachineAction: Encodable {
    var name: String
    var action: String
}

enum MachinesFormat {
    static func size(_ bytes: Int64) -> String {
        let gib = Double(bytes) / Double(1 << 30)
        return gib == gib.rounded() ? "\(Int(gib)) GiB" : String(format: "%.1f GiB", gib)
    }

    /// What saving a change does to the machine. The same words as the machine sheet.
    static func editNote(name: String, running: Bool) -> String {
        running ? "\(name) is running. Saving restarts it, because Colima applies changes only by starting the machine."
                : "\(name) is stopped. Saving starts it, because Colima applies changes only by starting the machine."
    }

    static func status(_ status: MachineStatus) -> String { status.rawValue.capitalized }

    static func table(_ machines: [Machine]) -> String {
        guard !machines.isEmpty else { return "No machines. Create one with: cdesk machines create <name>" }
        return Output.table(["NAME", "STATUS", "ARCH", "CPUS", "MEMORY", "DISK", "RUNTIME", "ADDRESS"], machines.map {
            [$0.name, status($0.status), $0.arch, String($0.cpus), size($0.memoryBytes), size($0.diskBytes), $0.runtime.rawValue, $0.address ?? "-"]
        })
    }

    static func detail(_ m: Machine) -> String {
        [
            "Name:        \(m.name)", "Status:      \(status(m.status))", "Arch:        \(m.arch)", "CPUs:        \(m.cpus)",
            "Memory:      \(size(m.memoryBytes))", "Disk:        \(size(m.diskBytes))", "Runtime:     \(m.runtime.rawValue)",
            "VM type:     \(m.vmType.rawValue)", "Mount type:  \(m.mountType.rawValue)", "Kubernetes:  \(m.kubernetes ? "on" : "off")",
            "Address:     \(m.address ?? "-")", "Socket:      \(m.dockerSocket ?? "-")",
        ].joined(separator: "\n")
    }
}

/// Prints an operation's progress lines (Colima's own words) to stderr in text mode, so a first create is not silent.
enum MachinesProgress {
    static func follow(_ global: GlobalOptions, clients: DeskClients = CLIRuntime.make(), _ body: (DeskClients) async throws -> Void) async throws {
        guard !global.json else { return try await body(clients) }
        let seen = LineCounter()
        let watcher = Task {
            for await operations in clients.operations.updates() { seen.print(operations) }
        }
        defer { watcher.cancel() }
        do { try await body(clients) } catch { seen.print(await clients.operations.current()); throw error }
        seen.print(await clients.operations.current())
    }

    private final class LineCounter: @unchecked Sendable {
        private let lock = NSLock()
        private var printed: [UUID: Int] = [:]

        func print(_ operations: [DeskOperation]) {
            lock.lock(); defer { lock.unlock() }
            for operation in operations {
                let done = printed[operation.id] ?? 0
                for line in operation.progress.dropFirst(done) { FileHandle.standardError.write(Data((line + "\n").utf8)) }
                printed[operation.id] = operation.progress.count
            }
        }
    }
}

@available(macOS 26, *)
struct MachineName: ParsableArguments {
    @Argument(help: "The machine's name (the Colima profile), e.g. default.") var name: String
}

@available(macOS 26, *)
struct MachinesList: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "list", abstract: "List the machines.")
    @OptionGroup var global: GlobalOptions

    func run() async throws {
        try await Output.run(global) {
            let machines = try await CLIRuntime.make().machines.list()
            Output.print(machines, global) { MachinesFormat.table(machines) }
        }
    }
}

@available(macOS 26, *)
struct MachinesStatus: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "status", abstract: "Show one machine, with its configuration with --config.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName
    @Flag(name: .long, help: "Also print the machine's configuration.") var config = false

    func run() async throws {
        try await Output.run(global) {
            let client = CLIRuntime.make().machines
            let machine = try await client.details(target.name)
            if config {
                let settings = try await client.config(target.name)
                struct Both: Encodable { var machine: Machine; var config: MachineConfig }
                Output.print(Both(machine: machine, config: settings), global) { MachinesFormat.detail(machine) + "\n\n" + MachinesConfigText.text(settings) }
            } else {
                Output.print(machine, global) { MachinesFormat.detail(machine) }
            }
        }
    }
}

@available(macOS 26, *)
struct MachinesStart: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "start", abstract: "Start a stopped machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName

    func run() async throws {
        try await Output.run(global) {
            try await MachinesProgress.follow(global) { try await $0.machines.start(target.name) }
            Output.print(MachineAction(name: target.name, action: "started"), global) { "Started \(target.name)" }
        }
    }
}

@available(macOS 26, *)
struct MachinesStop: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "stop", abstract: "Stop a running machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName
    @Flag(name: .long, help: "Force the machine to stop (colima stop --force), for a machine that hangs.") var force = false

    func run() async throws {
        try await Output.run(global) {
            try await MachinesProgress.follow(global) { clients in
                if force { try await clients.machines.forceStop(target.name) } else { try await clients.machines.stop(target.name) }
            }
            Output.print(MachineAction(name: target.name, action: "stopped"), global) { "Stopped \(target.name)" }
        }
    }
}

@available(macOS 26, *)
struct MachinesRestart: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "restart", abstract: "Restart a machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName

    func run() async throws {
        try await Output.run(global) {
            try await MachinesProgress.follow(global) { try await $0.machines.restart(target.name) }
            Output.print(MachineAction(name: target.name, action: "restarted"), global) { "Restarted \(target.name)" }
        }
    }
}

/// One option per field of `colima start`; create starts from the defaults, edit from the machine's current configuration.
@available(macOS 26, *)
struct ConfigOptions: ParsableArguments {
    @Option(help: "Number of CPUs.") var cpus: Int?
    @Option(help: "Memory in GiB.") var memory: Double?
    @Option(help: "Disk in GiB.") var disk: Int?
    @Option(name: .customLong("root-disk"), help: "Root disk in GiB.") var rootDisk: Int?
    @Option(name: .customLong("vm-type"), help: "vz, qemu or krunkit.") var vmType: VMType?
    @Option(help: "docker, containerd or incus.") var runtime: ContainerRuntime?
    @Option(help: "aarch64, x86_64 or host.") var arch: MachineArch?
    @Flag(inversion: .prefixedNo, help: "Run Kubernetes (k3s).") var kubernetes: Bool?
    @Option(name: .customLong("kubernetes-version"), help: "Kubernetes version, e.g. v1.33.4+k3s1.") var kubernetesVersion: String?
    @Flag(name: .customLong("rosetta"), inversion: .prefixedNo, help: "Rosetta for amd64 containers (vz only).") var rosetta: Bool?
    @Option(help: "Share a host folder: <path> or <path>:w for writable. Repeat for more; replaces the current list.") var mount: [String] = []
    @Option(name: .customLong("mount-type"), help: "virtiofs, sshfs or 9p.") var mountType: MountType?
    @Flag(name: .customLong("network-address"), inversion: .prefixedNo, help: "Give the machine a reachable IP address.") var networkAddress: Bool?
    @Option(help: "A DNS server. Repeat for more; replaces the current list.") var dns: [String] = []
    @Option(help: "An environment variable of the VM as KEY=VALUE. Repeat for more; replaces the current list.") var env: [String] = []
    @Option(help: "The machine's host name.") var hostname: String?
    @Flag(name: .customLong("ssh-agent"), inversion: .prefixedNo, help: "Forward the host's SSH agent.") var sshAgent: Bool?
    @Option(name: .customLong("port-forwarder"), help: "ssh, grpc or none.") var portForwarder: PortForwarder?
    @Flag(inversion: .prefixedNo, help: "Make docker commands use this machine (on for your first machine, off after; colima itself always switches).") var activate: Bool?

    func apply(to base: MachineConfig) throws -> MachineConfig {
        var c = base
        if let cpus { c.cpus = cpus }
        if let memory { c.memoryGiB = memory }
        if let disk { c.diskGiB = disk }
        if let rootDisk { c.rootDiskGiB = rootDisk }
        if let vmType { c.vmType = vmType }
        if let runtime { c.runtime = runtime }
        if let arch { c.arch = arch }
        if let kubernetes { c.kubernetes = kubernetes }
        if let kubernetesVersion { c.kubernetesVersion = kubernetesVersion }
        if let rosetta { c.vzRosetta = rosetta }
        if !mount.isEmpty {
            c.mounts = mount.map { $0.hasSuffix(":w") ? MachineMount(location: String($0.dropLast(2)), writable: true) : MachineMount(location: $0) }
        }
        if let mountType { c.mountType = mountType }
        if let networkAddress { c.networkAddress = networkAddress }
        if !dns.isEmpty { c.dns = dns }
        if !env.isEmpty {
            var values: [String: String] = [:]
            for pair in env {
                guard let eq = pair.firstIndex(of: "="), eq != pair.startIndex else {
                    throw DeskError(.invalidInput, "\"\(pair)\" is not KEY=VALUE", recovery: "Write --env KEY=VALUE")
                }
                values[String(pair[..<eq])] = String(pair[pair.index(after: eq)...])
            }
            c.env = values
        }
        if let hostname { c.hostname = hostname }
        if let sshAgent { c.sshAgent = sshAgent }
        if let portForwarder { c.portForwarder = portForwarder }
        if let activate { c.activate = activate }
        return c
    }
}

enum MachinesConfigText {
    static func text(_ c: MachineConfig) -> String {
        [
            "Configuration of \(c.name)", "  CPUs:          \(c.cpus)", "  Memory:        \(c.memoryGiB) GiB", "  Disk:          \(c.diskGiB) GiB",
            "  Root disk:     \(c.rootDiskGiB) GiB", "  VM type:       \(c.vmType.rawValue)", "  Runtime:       \(c.runtime.rawValue)",
            "  Arch:          \(c.arch.rawValue)", "  Kubernetes:    \(c.kubernetes ? "on \(c.kubernetesVersion ?? "")" : "off")",
            "  Mount type:    \(c.mountType.rawValue)", "  Mounts:        \(c.mounts.map { $0.writable ? "\($0.location):w" : $0.location }.joined(separator: ", "))",
            "  DNS:           \(c.dns.joined(separator: ", "))", "  Network addr.: \(c.networkAddress ? "on" : "off")",
            "  Hostname:      \(c.hostname ?? "-")",
        ].joined(separator: "\n")
    }
}

@available(macOS 26, *)
struct MachinesCreate: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "create", abstract: "Create and start a machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName
    @OptionGroup var options: ConfigOptions

    func run() async throws {
        try await Output.run(global) {
            let config = try options.apply(to: MachineConfig(name: target.name))
            try await MachinesProgress.follow(global) { try await $0.machines.create(config) }
            Output.print(MachineAction(name: target.name, action: "created"), global) { "Created \(target.name)" }
        }
    }
}

@available(macOS 26, *)
struct MachinesEdit: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "edit", abstract: "Change a machine's configuration. Colima applies a change only by starting the machine: a running machine restarts and a stopped machine is started. Colima cannot change the architecture, VM type, runtime, mount type or disk size downwards of an existing machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName
    @OptionGroup var options: ConfigOptions

    func run() async throws {
        try await Output.run(global) {
            let clients = CLIRuntime.make()
            let config = try options.apply(to: try await clients.machines.config(target.name))
            // Colima applies a change only by starting the machine: say so before it happens (b-rev-1-14), the same words as the sheet.
            if !global.json, let machine = try? await clients.machines.details(target.name) {
                FileHandle.standardError.write(Data((MachinesFormat.editNote(name: target.name, running: machine.status == .running) + "\n").utf8))
            }
            try await MachinesProgress.follow(global, clients: clients) { try await $0.machines.edit(config) }
            Output.print(MachineAction(name: target.name, action: "edited"), global) { "Edited \(target.name)" }
        }
    }
}

@available(macOS 26, *)
struct MachinesDelete: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "delete", abstract: "Delete a machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName
    @Flag(name: [.short, .long], help: "Do not ask.") var force = false
    @Flag(name: .customLong("yes"), help: "Same as --force.") var yes = false
    @Flag(help: "Also delete the container data disk.") var data = false

    func run() async throws {
        try await Output.run(global) {
            if !(force || yes) {
                guard isatty(STDIN_FILENO) != 0 else {
                    throw DeskError(.invalidInput, "Deleting \(target.name) needs confirmation", recovery: "Add --force to delete without asking")
                }
                FileHandle.standardError.write(Data("Delete machine \(target.name)\(data ? " and its data" : "")? [y/N] ".utf8))
                guard let answer = readLine(), ["y", "yes"].contains(answer.lowercased()) else { throw DeskError(.cancelled, "Cancelled") }
            }
            try await MachinesProgress.follow(global) { try await $0.machines.delete(target.name, data) }
            Output.print(MachineAction(name: target.name, action: "deleted"), global) { "Deleted \(target.name)" }
        }
    }
}

@available(macOS 26, *)
struct MachinesUsage: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "usage", abstract: "Show CPU, memory and disk use inside a running machine.")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName

    func run() async throws {
        try await Output.run(global) {
            let usage = try await CLIRuntime.make().machines.usage(target.name)
            Output.print(usage, global) {
                [
                    "CPU:     \(String(format: "%.0f", usage.cpuPercent)) %",
                    "Memory:  \(MachinesFormat.size(usage.memoryUsedBytes)) of \(MachinesFormat.size(usage.memoryTotalBytes))",
                    "Disk:    \(MachinesFormat.size(usage.diskUsedBytes)) of \(MachinesFormat.size(usage.diskTotalBytes))",
                    "Uptime:  \(usage.uptimeSeconds) s",
                ].joined(separator: "\n")
            }
        }
    }
}

@available(macOS 26, *)
struct MachinesSSH: AsyncParsableCommand {
    static let configuration = CommandConfiguration(commandName: "ssh", abstract: "Open a shell in a running machine (needs a terminal).")
    @OptionGroup var global: GlobalOptions
    @OptionGroup var target: MachineName

    func run() async throws {
        try await Output.run(global) {
            var window = winsize()
            let size = ioctl(STDOUT_FILENO, TIOCGWINSZ, &window) == 0 && window.ws_col > 0
                ? TerminalSize(columns: Int(window.ws_col), rows: Int(window.ws_row)) : TerminalSize()
            let session = try await CLIRuntime.make().exec.machine(target.name, size)
            let raw = RawTerminal.enter()
            defer { raw?.restore() }
            // A resized window reaches the machine's shell.
            signal(SIGWINCH, SIG_IGN)
            let winch = DispatchSource.makeSignalSource(signal: SIGWINCH, queue: .global())
            winch.setEventHandler {
                var window = winsize()
                guard ioctl(STDOUT_FILENO, TIOCGWINSZ, &window) == 0, window.ws_col > 0 else { return }
                let size = TerminalSize(columns: Int(window.ws_col), rows: Int(window.ws_row))
                Task { try? await session.resize(size) }
            }
            winch.resume()
            defer { winch.cancel() }
            let input = Task.detached {
                var buffer = [UInt8](repeating: 0, count: 4096)
                while !Task.isCancelled {
                    let count = read(STDIN_FILENO, &buffer, buffer.count)
                    if count <= 0 { break }
                    try? await session.write(Array(buffer[0..<count]))
                }
            }
            defer { input.cancel() }
            for try await chunk in session.output { FileHandle.standardOutput.write(Data(chunk)) }
            let code = await session.exitCode() ?? 0
            await session.close()
            if code != 0 { throw ExitCode(code) }
        }
    }
}

/// The terminal in raw mode while a shell runs.
struct RawTerminal {
    private var saved: termios

    static func enter() -> RawTerminal? {
        guard isatty(STDIN_FILENO) != 0 else { return nil }
        var original = termios()
        tcgetattr(STDIN_FILENO, &original)
        var raw = original
        cfmakeraw(&raw)
        tcsetattr(STDIN_FILENO, TCSANOW, &raw)
        return RawTerminal(saved: original)
    }

    func restore() {
        var original = saved
        tcsetattr(STDIN_FILENO, TCSANOW, &original)
    }
}
