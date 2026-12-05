import ArgumentParser
import DeskKit
import Foundation

/// `cdesk containers`: list, inspect, start, stop, restart, remove, logs and exec on the containers of a machine.
@available(macOS 26, *)
public struct ContainersCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "containers",
        abstract: "Containers of a machine: list, inspect, start, stop, restart, remove, logs, exec.",
        subcommands: [List.self, Inspect.self, Start.self, Stop.self, Restart.self, Remove.self, Logs.self, Exec.self],
        defaultSubcommand: List.self
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}
}

/// The machine every `containers` subcommand works on.
struct MachineOption: ParsableArguments {
    @Option(name: [.short, .customLong("machine")], help: "Machine name.")
    var machine = "default"
}

/// One line of a result.
struct ActionResult: Codable {
    var id: String
    var name: String
    var action: String
}

@available(macOS 26, *)
extension ContainersCommand {
    // MARK: ls

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List containers.", aliases: ["list", "ps"])
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Flag(name: .shortAndLong, help: "Include stopped containers.") var all = false
        @Option(help: "Only containers of this Compose project.") var project: String?
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                var rows = try await CLIRuntime.make().containers.list(machine.machine)
                if !all && project == nil { rows = rows.filter { $0.state.isRunning } }
                if let project { rows = rows.filter { $0.composeProject == project } }
                Output.print(rows, global) {
                    Output.table(["ID", "NAME", "IMAGE", "STATE", "PROJECT", "PORTS"], rows.map {
                        [$0.shortID, $0.name, $0.image, $0.state.rawValue, $0.composeProject ?? "-", portsText($0.ports)]
                    })
                }
            }
        }
    }

    // MARK: inspect

    public struct Inspect: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "inspect", abstract: "Show the details of a container.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Argument(help: "Container id or name.") var container: String
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let details = try await CLIRuntime.make().containers.inspect(machine.machine, container)
                Output.print(details, global) {
                    let c = details.container
                    var lines = [("Name", c.name), ("Id", c.id), ("Image", c.image), ("State", c.state.rawValue), ("Status", c.status),
                                 ("Project", c.composeProject ?? "-"), ("Command", (details.entrypoint + details.command).joined(separator: " ")),
                                 ("Ports", portsText(c.ports)), ("Networks", c.networks.joined(separator: ", ")),
                                 ("Address", details.ipAddress ?? "-"), ("Restarts", String(c.restarts)), ("Restart policy", details.restartPolicy)]
                    lines += c.mounts.map { ("Mount", "\($0.source) -> \($0.destination)\($0.readOnly ? " (read only)" : "")") }
                    return lines.map { "\($0.0.padding(toLength: 15, withPad: " ", startingAt: 0))\($0.1)" }.joined(separator: "\n")
                }
            }
        }
    }

    // MARK: start, stop, restart

    public struct Start: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "start", abstract: "Start containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act("start", global, machine.machine, project, containers) }
    }

    public struct Stop: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "stop", abstract: "Stop containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act("stop", global, machine.machine, project, containers) }
    }

    public struct Restart: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "restart", abstract: "Restart containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act("restart", global, machine.machine, project, containers) }
    }

    // MARK: rm

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Remove containers.", aliases: ["remove"])
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Flag(name: .shortAndLong, help: "Remove running containers too.") var force = false
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act("remove", global, machine.machine, project, containers, force: force) }
    }

    // MARK: logs

    public struct Logs: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "logs", abstract: "Print the logs of a container.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Flag(name: .shortAndLong, help: "Keep streaming new lines.") var follow = false
        @Option(help: "Lines from the end (a number, or all).") var tail = "all"
        @Flag(name: .shortAndLong, help: "Show the time of each line.") var timestamps = false
        @Argument(help: "Container id or name.") var container: String
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                guard tail == "all" || Int(tail) != nil else { throw DeskError(.invalidInput, "--tail takes a number or all") }
                let options = LogOptions(tail: Int(tail), follow: follow, timestamps: true)
                let stream = CLIRuntime.make().containers.logs(machine.machine, container, options)
                var collected: [LogLine] = []
                for try await line in stream {
                    if global.json && !follow { collected.append(line); continue }
                    if global.json {
                        FileHandle.standardOutput.write(Data((Output.compactJSON(line) + "\n").utf8))
                    } else {
                        let prefix = timestamps ? (line.time.map { timestampText($0) + " " } ?? "") : ""
                        let handle = line.stream == .stderr ? FileHandle.standardError : FileHandle.standardOutput
                        handle.write(Data((prefix + line.text + "\n").utf8))
                    }
                }
                if global.json && !follow { Output.print(collected, global) { "" } }
            }
        }
    }

    // MARK: exec

    public struct Exec: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(
            commandName: "exec", abstract: "Run a command in a container (with a terminal) and exit with its code.",
            discussion: "Example: cdesk containers exec shop-web-1 -- ls /etc"
        )
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Argument(help: "Container id or name.") var container: String
        @Argument(parsing: .postTerminator, help: "Command and arguments (default /bin/sh).") var command: [String] = []
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let clients = CLIRuntime.make()
                let session = try await clients.exec.container(machine.machine, container, command.isEmpty ? ["/bin/sh"] : command, TerminalSize())
                let forwarder = isatty(0) != 0 ? Task.detached {
                    while let data = Optional(FileHandle.standardInput.availableData), !data.isEmpty { try? await session.write([UInt8](data)) }
                } : nil
                var output: [UInt8] = []
                for try await bytes in session.output {
                    if global.json { output += bytes } else { FileHandle.standardOutput.write(Data(bytes)) }
                }
                forwarder?.cancel()
                var code: Int32?
                for _ in 0..<50 {
                    code = await session.exitCode()
                    if code != nil { break }
                    try await Task.sleep(for: .milliseconds(100))
                }
                await session.close()
                if global.json {
                    struct Result: Codable { var output: String; var exitCode: Int32? }
                    Output.print(Result(output: String(decoding: output, as: UTF8.self), exitCode: code), global) { "" }
                }
                if let code, code != 0 { throw ExitCode(code) }
            }
        }
    }
}

// MARK: Shared

@available(macOS 26, *)
private func act(_ action: String, _ global: GlobalOptions, _ machine: String, _ project: String?, _ ids: [String], force: Bool = false) async throws {
    try await Output.run(global) {
        let client = CLIRuntime.make().containers
        var targets: [(id: String, name: String)] = ids.map { ($0, $0) }
        if let project {
            let members = try await client.list(machine).filter { $0.composeProject == project }
            guard !members.isEmpty else { throw DeskError(.containerNotFound, "No Compose project named \(project)", recovery: "Run cdesk containers ls --all to see the projects") }
            // Stop-like actions take dependents first.
            targets += (action == "start" || action == "restart" ? members : members.reversed()).map { ($0.id, $0.name) }
        }
        guard !targets.isEmpty else { throw DeskError(.invalidInput, "Name a container or use --project") }
        var results: [ActionResult] = []
        for target in targets {
            switch action {
            case "start": try await client.start(machine, target.id)
            case "stop": try await client.stop(machine, target.id)
            case "restart": try await client.restart(machine, target.id)
            default: try await client.remove(machine, target.id, force)
            }
            results.append(ActionResult(id: target.id, name: target.name, action: action))
        }
        Output.print(results, global) { results.map { "\(action == "remove" ? "removed" : action + (action == "stop" ? "ped" : "ed")) \($0.name)" }.joined(separator: "\n") }
    }
}

func portsText(_ ports: [PortBinding]) -> String {
    let text = ports.map { port in
        port.hostPort.map { "\($0)->\(port.containerPort)/\(port.proto)" } ?? "\(port.containerPort)/\(port.proto)"
    }.joined(separator: ", ")
    return text.isEmpty ? "-" : text
}

func timestampText(_ date: Date) -> String {
    date.formatted(.iso8601.year().month().day().timeSeparator(.colon).time(includingFractionalSeconds: true).timeZone(separator: .omitted))
}
