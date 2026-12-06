import ArgumentParser
import DeskKit
import Foundation

/// `cdesk containers`: list, inspect, start, stop, restart, remove, logs and exec on the containers of a machine.
@available(macOS 26, *)
public struct ContainersCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "containers",
        abstract: "Containers of a machine: list, inspect, start, stop, restart, kill, pause, unpause, remove, logs, exec.",
        subcommands: [List.self, Inspect.self, Start.self, Stop.self, Restart.self, Kill.self, Pause.self, Unpause.self, Remove.self, Logs.self, Exec.self],
        defaultSubcommand: List.self
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}
}

/// The machine every `containers` subcommand works on: `--machine`, else docker's running machine, else the first running one (spec S16).
typealias MachineOption = ResourceMachineOption

/// What `ls` shows without `--all`: what `docker ps` shows (everything but created, exited and dead).
func isListedByDefault(_ state: ContainerState) -> Bool {
    switch state {
    case .running, .restarting, .paused, .removing: true
    case .created, .exited, .dead: false
    }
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
                var rows = try await CLIRuntime.make().containers.list(machine.resolve())
                if let project { rows = rows.filter { $0.composeProject == project } }
                if !all { rows = rows.filter { isListedByDefault($0.state) } }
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
                let details = try await CLIRuntime.make().containers.inspect(machine.resolve(), container)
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
        public func run() async throws { try await act(.start, global, machine, project, containers) }
    }

    public struct Stop: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "stop", abstract: "Stop containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(.stop, global, machine, project, containers) }
    }

    public struct Kill: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "kill", abstract: "Kill running containers (SIGKILL, or the signal of --signal).")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Option(name: [.short, .long], help: "The signal to send: a name like SIGTERM or HUP, or a number (default SIGKILL).") var signal: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(.kill, global, machine, project, containers, signal: signal) }
    }

    public struct Pause: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "pause", abstract: "Pause containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(.pause, global, machine, project, containers) }
    }

    public struct Unpause: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "unpause", abstract: "Unpause containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(.unpause, global, machine, project, containers) }
    }

    public struct Restart: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "restart", abstract: "Restart containers.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(.restart, global, machine, project, containers) }
    }

    // MARK: rm

    public struct Remove: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "rm", abstract: "Remove containers.", aliases: ["remove"])
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Flag(name: .shortAndLong, help: "Remove running containers too.") var force = false
        @Option(help: "Act on every container of this Compose project.") var project: String?
        @Flag(name: .shortAndLong, help: "Do not ask before removing a whole project.") var yes = false
        @Argument(help: "Container ids or names.") var containers: [String] = []
        public init() {}
        public func run() async throws { try await act(nil, global, machine, project, containers, force: force, confirmed: yes) }
    }

    // MARK: logs

    public struct Logs: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "logs", abstract: "Print the logs of a container.")
        @OptionGroup var global: GlobalOptions
        @OptionGroup var machine: MachineOption
        @Flag(name: .shortAndLong, help: "Keep streaming new lines.") var follow = false
        @Option(help: "Lines from the end (a number, or all).") var tail = "all"
        @Flag(name: .shortAndLong, help: "Show the time of each line.") var timestamps = false
        @Option(help: "Only lines since this time: a duration (90s, 10m, 2h, 1d) or a date (2026-12-05T10:00:00Z).") var since: String?
        @Argument(help: "Container id or name.") var container: String
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                guard tail == "all" || Int(tail) != nil else { throw DeskError(.invalidInput, "--tail takes a number or all") }
                let sinceDate = try since.map { try parseSince($0, now: Date()) }
                let options = LogOptions(tail: Int(tail), follow: follow, since: sinceDate, timestamps: true)
                let stream = try await CLIRuntime.make().containers.logs(machine.resolve(), container, options)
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
                let session = try await clients.exec.container(machine.resolve(), container, command.isEmpty ? ["/bin/sh"] : command, TerminalSize())
                // A terminal forwards what is typed. A pipe is forwarded on its own thread, and its end closes the command's input
                // (Ctrl-D, as a terminal sends it), so `echo x | cdesk containers exec c -- cat` ends.
                let forwarder = isatty(0) != 0 ? Task.detached {
                    while let data = Optional(FileHandle.standardInput.availableData), !data.isEmpty { try? await session.write([UInt8](data)) }
                } : pipeForwarder(session)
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
                guard let code else {
                    throw DeskError(.commandFailed, "The command ended but Docker did not report its exit code", recovery: "Run it again, or check the container with cdesk containers inspect")
                }
                if code != 0 { throw ExitCode(code) }
            }
        }
    }
}

// MARK: Shared

@available(macOS 26, *)
private func act(_ action: ContainerAction?, _ global: GlobalOptions, _ target: ResourceMachineOption, _ project: String?, _ ids: [String],
                 force: Bool = false, confirmed: Bool = false, signal: String? = nil) async throws {
    try await Output.run(global) {
        let signal = try signal.map(normalizedSignal)
        let machine = try await target.resolve()
        let client = CLIRuntime.make().containers
        if action == nil, project != nil, !force, !confirmed, !confirmsProjectRemoval(project ?? "") {
            throw DeskError(.invalidInput, "Removing a whole project needs a yes", recovery: "Add --yes to remove every container of the project (and --force for running ones)")
        }
        let results = try await ContainerOps.run(client, machine: machine, action: action, project: project, ids: ids, force: force, signal: signal)
        Output.print(results, global) { ContainerOps.text(results) }
        if results.contains(where: { $0.outcome == .failed }) { throw ExitCode.failure }
    }
}

/// Asks on a terminal; without one the answer is no.
private func confirmsProjectRemoval(_ project: String) -> Bool {
    guard isatty(0) != 0 else { return false }
    FileHandle.standardError.write(Data("Remove every container of project \(project)? [y/N] ".utf8))
    return readLine()?.lowercased().hasPrefix("y") ?? false
}

/// The actions of `cdesk containers start|stop|restart|kill|pause|unpause|rm`, on ids or a Compose project, one result per container.
enum ContainerOps {
    static func run(_ client: ContainersClient, machine: String, action: ContainerAction?, project: String?, ids: [String], force: Bool, signal: String? = nil) async throws -> [ProjectMemberResult] {
        guard project != nil || !ids.isEmpty else { throw DeskError(.invalidInput, "Name a container or use --project") }
        var results: [ProjectMemberResult] = []
        if let project {
            if let signal, action == .kill {
                let members = try await client.list(machine).filter { $0.composeProject == project && $0.state.isRunning }
                for member in members {
                    do { try await client.killSignal(machine, member.id, signal); results.append(ProjectMemberResult(id: member.id, name: member.name, action: "kill", outcome: .done, performed: sentPerformed(signal))) }
                    catch { results.append(ProjectMemberResult(id: member.id, name: member.name, action: "kill", outcome: .failed, error: DeskError.wrap(error))) }
                }
            } else if let action {
                results += try await client.projectAction(machine, project, action)
            } else {
                results += try await client.removeProject(machine, project, force)
            }
        }
        for id in ids {
            let name = action?.rawValue ?? "remove"
            var performed: String?
            do {
                switch action {
                case .start: try await client.start(machine, id)
                case .stop: try await client.stop(machine, id)
                case .restart: try await client.restart(machine, id)
                case .kill: if let signal { try await client.killSignal(machine, id, signal); performed = sentPerformed(signal) } else { try await client.kill(machine, id) }
                case .pause: try await client.pause(machine, id)
                case .unpause: try await client.unpause(machine, id)
                case nil: try await client.remove(machine, id, force)
                }
                results.append(ProjectMemberResult(id: id, name: id, action: name, outcome: .done, performed: performed))
            } catch {
                results.append(ProjectMemberResult(id: id, name: id, action: name, outcome: .failed, error: DeskError.wrap(error)))
            }
        }
        // A single container that fails is the command's error (message and hint), as before; several are reported one by one.
        if project == nil, results.count == 1, let failure = results[0].error { throw failure }
        return results
    }

    /// What a signal other than KILL did: it was sent (the container may keep running), not "killed". nil for KILL.
    static func sentPerformed(_ signal: String) -> String? {
        signal == "SIGKILL" || signal == "9" ? nil : "sent \(signal.allSatisfy(\.isNumber) ? "signal " : "")\(signal)"
    }

    static func text(_ results: [ProjectMemberResult]) -> String {
        results.map { result in
            switch result.outcome {
            case .done:
                if let performed = result.performed, performed.hasPrefix("sent ") { return "\(performed) to \(result.name)" }
                return "\(past(result.performed ?? result.action)) \(result.name)"
            case .skipped:
                return "skipped \(result.name) (already \(state(result.action)))"
            case .failed:
                return "failed \(result.name): \(result.error?.message ?? "unknown error")" + (result.error?.recovery.map { " (\($0))" } ?? "")
            }
        }.joined(separator: "\n")
    }

    static func past(_ action: String) -> String {
        switch action {
        case "remove": "removed"
        case "stop": "stopped"
        case "unpause": "unpaused"
        case "pause": "paused"
        default: action + "ed"
        }
    }

    static func state(_ action: String) -> String {
        switch action {
        case "start": "running"
        case "stop", "kill": "stopped"
        case "pause": "paused"
        case "unpause": "not paused"
        default: "done"
        }
    }
}

/// `--since`: a duration back from now (`90s`, `10m`, `2h`, `1d`) or an ISO 8601 date.
func parseSince(_ text: String, now: Date) throws -> Date {
    let trimmed = text.trimmingCharacters(in: .whitespaces)
    if let unit = trimmed.last, let amount = Double(trimmed.dropLast()), amount >= 0 {
        let seconds: Double? = switch unit { case "s": 1; case "m": 60; case "h": 3_600; case "d": 86_400; default: nil }
        if let seconds { return now.addingTimeInterval(-amount * seconds) }
    }
    let formatter = ISO8601DateFormatter()
    if let date = formatter.date(from: trimmed) { return date }
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    if let date = formatter.date(from: trimmed) { return date }
    throw DeskError(.invalidInput, "--since does not understand \(text)", recovery: "Use a duration like 10m or 2h, or a date like 2026-12-05T10:00:00Z")
}

/// Copies a piped stdin into the session on a thread of its own (a blocking read must not sit in the async pool) and sends Ctrl-D at the end.
private func pipeForwarder(_ session: any TerminalSession) -> Task<Void, Never>? {
    guard isatty(0) == 0 else { return nil }
    return Task.detached {
        let (stream, continuation) = AsyncStream<Data>.makeStream()
        let reader = Thread {
            while true {
                let data = FileHandle.standardInput.availableData
                if data.isEmpty { break }
                continuation.yield(data)
            }
            continuation.finish()
        }
        reader.start()
        for await data in stream { try? await session.write([UInt8](data)) }
        try? await session.write([4])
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

/// `--signal`: SIGTERM, TERM, term or a number 1...64, as the engine takes it (SIG prefix, upper case).
func normalizedSignal(_ text: String) throws -> String {
    let trimmed = text.trimmingCharacters(in: .whitespaces).uppercased()
    if let number = Int(trimmed), (1...64).contains(number) { return String(number) }
    let name = trimmed.hasPrefix("SIG") ? String(trimmed.dropFirst(3)) : trimmed
    guard !name.isEmpty, Int(name) == nil, name.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "+" || $0 == "-" }) else {
        throw DeskError(.invalidInput, "--signal does not understand \(text)", recovery: "Use a name like SIGTERM or HUP, or a number like 15")
    }
    return "SIG" + name
}
