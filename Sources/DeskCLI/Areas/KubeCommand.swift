import ArgumentParser
import DeskKit
import Foundation

/// `cdesk kube`: Kubernetes of a machine: pods, services, logs, delete, port-forward.
@available(macOS 26, *)
public struct KubeCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "kube",
        abstract: "Kubernetes of a machine: pods, services, logs, delete, port-forward.",
        subcommands: [Pods.self, Services.self, Namespaces.self, Logs.self, Delete.self, Forward.self]
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public func run() async throws {
        throw CleanExit.helpRequest(self)
    }

    /// Options every kube subcommand takes.
    public struct Target: ParsableArguments {
        @OptionGroup public var machineOption: ResourceMachineOption

        @Option(name: [.customShort("n"), .long], help: "A namespace (pods and services: all namespaces when absent).")
        public var namespace: String?

        public init() {}
    }

    public static func age(_ date: Date, now: Date = Date()) -> String {
        let seconds = max(0, Int(now.timeIntervalSince(date)))
        switch seconds {
        case ..<60: return "\(seconds)s"
        case ..<3600: return "\(seconds / 60)m"
        case ..<86_400: return "\(seconds / 3600)h"
        default: return "\(seconds / 86_400)d"
        }
    }

    public struct Pods: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "pods", abstract: "List the pods.")
        @OptionGroup public var global: GlobalOptions
        @OptionGroup public var target: Target
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.machineOption.resolve()
                let pods = try await CLIRuntime.make().kube.pods(machine, target.namespace)
                Output.print(pods, global) {
                    if pods.isEmpty { return target.namespace.map { "No pods in \($0)" } ?? "No pods" }
                    return Output.table(["NAMESPACE", "NAME", "READY", "STATUS", "RESTARTS", "AGE", "IP", "NODE"], pods.map {
                        [$0.namespace, $0.name, "\($0.ready)/\($0.total)", $0.phase, "\($0.restarts)", KubeCommand.age($0.created), $0.ip ?? "-", $0.node ?? "-"]
                    })
                }
            }
        }
    }

    public struct Services: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "services", abstract: "List the services.")
        @OptionGroup public var global: GlobalOptions
        @OptionGroup public var target: Target
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let machine = try await target.machineOption.resolve()
                let services = try await CLIRuntime.make().kube.services(machine, target.namespace)
                Output.print(services, global) {
                    if services.isEmpty { return target.namespace.map { "No services in \($0)" } ?? "No services" }
                    return Output.table(["NAMESPACE", "NAME", "TYPE", "CLUSTER-IP", "EXTERNAL-IP", "PORTS", "AGE"], services.map { service in
                        let ports = service.ports.map { port in
                            "\(port.port)" + (port.nodePort.map { ":\($0)" } ?? "") + "/\(port.proto)"
                        }.joined(separator: ",")
                        return [service.namespace, service.name, service.type, service.clusterIP ?? "-", service.externalIP ?? "-", ports.isEmpty ? "-" : ports, KubeCommand.age(service.created)]
                    })
                }
            }
        }
    }

    public struct Namespaces: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "namespaces", abstract: "List the namespaces.")
        @OptionGroup public var global: GlobalOptions
        @OptionGroup var machineOption: ResourceMachineOption
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let machine = try await machineOption.resolve()
                let names = try await CLIRuntime.make().kube.namespaces(machine)
                Output.print(names, global) { Output.table(["NAMESPACE"], names.map { [$0] }) }
            }
        }
    }

    public struct Logs: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "logs", abstract: "Print the latest lines of a pod's log (--limit of them; stops when the log goes quiet; --follow keeps going; --previous reads the container that ran before the last restart).")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "The pod.") public var pod: String
        @OptionGroup var machineOption: ResourceMachineOption
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        @Option(name: [.customShort("c"), .long], help: "The container (default: the first).") var container: String?
        @Option(name: .long, help: "The latest this many lines (kubectl's --tail).") public var limit = 200
        @Flag(name: .long, help: "The log of the previous container (why a pod crashed).") public var previous = false
        @Flag(name: [.customShort("f"), .long], help: "Keep following until interrupted.") public var follow = false
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let machine = try await machineOption.resolve()
                let stream = CLIRuntime.make().kube.logsTail(machine, namespace, pod, container, limit, previous)
                let lines = try await Self.collect(stream, limit: follow ? nil : limit, idle: follow ? nil : .seconds(2), echo: !global.json)
                if global.json { Output.print(lines, global) { "" } }
            }
        }

        /// Reads the stream; prints each line as text when `echo`.
        static func collect(_ stream: AsyncThrowingStream<LogLine, any Error>, limit: Int?, idle: Duration?, echo: Bool) async throws -> [LogLine] {
            var lines: [LogLine] = []
            let box = LineBox()
            let reader = Task {
                for try await line in stream {
                    await box.add(line)
                    if echo {
                        print(line.text)
                        fflush(stdout)
                    }
                    if let limit, await box.count >= limit { return }
                }
            }
            if let idle {
                // Stop when nothing arrived for `idle`.
                Task {
                    var seen = -1
                    while !reader.isCancelled {
                        let now = await box.count
                        if now == seen { reader.cancel(); return }
                        seen = now
                        try? await Task.sleep(for: idle)
                    }
                }
            }
            do { try await reader.value } catch is CancellationError {}
            lines = await box.lines
            return lines
        }
    }

    public struct Delete: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "delete", abstract: "Delete a pod or a service.")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "pod or service.") var kind: KubeObjectKind
        @Argument(help: "The name.") public var name: String
        @OptionGroup var machineOption: ResourceMachineOption
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        @Flag(name: [.short, .long], help: "Delete a service without asking (nothing recreates it).") public var force = false
        @Flag(name: .customLong("yes"), help: "Same as --force.") public var yes = false
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                if kind == .service && !(force || yes) {
                    guard isatty(STDIN_FILENO) != 0 else {
                        throw DeskError(.invalidInput, "Deleting service \(namespace)/\(name) needs confirmation", recovery: "Add --force to delete without asking")
                    }
                    FileHandle.standardError.write(Data("Delete service \(namespace)/\(name)? [y/N] ".utf8))
                    guard let answer = readLine(), ["y", "yes"].contains(answer.lowercased()) else { throw DeskError(.cancelled, "Cancelled") }
                }
                let machine = try await machineOption.resolve()
                try await CLIRuntime.make().kube.delete(machine, kind, namespace, name)
                let result = DeleteResult(kind: kind.rawValue, namespace: namespace, name: name)
                Output.print(result, global) { "Deleted \(kind.rawValue) \(namespace)/\(name)" }
            }
        }
    }

    public struct Forward: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "forward", abstract: "Forward a local port to a service (or pod/NAME); prints the local address and keeps forwarding until interrupted. The forward lives as long as this command: Ctrl-C stops it.")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "The service, or pod/NAME for a pod.") public var service: String
        @Argument(help: "The service port.") var remotePort: Int
        @OptionGroup var machineOption: ResourceMachineOption
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        @Option(name: .long, help: "The local port (default: a free one).") public var localPort: Int?
        @Flag(name: .long, help: "Print the address and stop the forward again at once.") public var noWait = false
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let kube = CLIRuntime.make().kube
                let machine = try await machineOption.resolve()
                let forward = try await kube.portForward(machine, namespace, service, remotePort, localPort)
                Output.print(ForwardResult(forward), global) { "Forwarding \(forward.url) -> \(namespace)/\(service):\(remotePort)" }
                fflush(stdout)
                if noWait {
                    try await kube.stopPortForward(forward.id)
                    return
                }
                try await Self.hold(kube, forward)
            }
        }

        /// Keeps the process alive while kubectl forwards; stops the forward on SIGINT/SIGTERM and fails with kubectl's words when it dies.
        static func hold(_ kube: KubeClient, _ forward: PortForward, poll: Duration = .seconds(1)) async throws {
            let signals = SignalWatch([SIGINT, SIGTERM])
            defer { signals.cancel() }
            while !signals.fired {
                try? await Task.sleep(for: poll)
                let alive = (try? await kube.portForwards())?.contains { $0.id == forward.id } ?? true
                if !alive {
                    let said = await kube.portForwardFailure(forward.id) ?? "kubectl port-forward ended"
                    throw DeskError(.commandFailed, "The port forward ended: \(said)", recovery: "Run the command again")
                }
            }
            try? await kube.stopPortForward(forward.id)
        }
    }
}

/// SIGINT and SIGTERM as a flag (the default action would leave kubectl running).
final class SignalWatch: @unchecked Sendable {
    private let lock = NSLock()
    private var flag = false
    private var sources: [DispatchSourceSignal] = []
    var fired: Bool { lock.withLock { flag } }

    init(_ signals: [Int32]) {
        for number in signals {
            signal(number, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: number, queue: .global())
            source.setEventHandler { [self] in lock.withLock { flag = true } }
            source.resume()
            sources.append(source)
        }
    }

    func cancel() { sources.forEach { $0.cancel() } }
}

extension KubeObjectKind: ExpressibleByArgument {}

struct DeleteResult: Codable { var kind: String; var namespace: String; var name: String }

/// A port forward as `--json` prints it: every field of `PortForward` plus its `url` (a computed property the synthesized coding leaves out).
public struct ForwardResult: Encodable {
    public var forward: PortForward
    public init(_ forward: PortForward) { self.forward = forward }

    private enum Keys: String, CodingKey { case url }

    public func encode(to encoder: any Encoder) throws {
        try forward.encode(to: encoder)
        var container = encoder.container(keyedBy: Keys.self)
        try container.encode(forward.url, forKey: .url)
    }
}

private actor LineBox {
    var lines: [LogLine] = []
    var count: Int { lines.count }
    func add(_ line: LogLine) { lines.append(line) }
}
