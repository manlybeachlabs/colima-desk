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
        @Option(name: [.customShort("m"), .long], help: "The machine (default: default).")
        public var machine = "default"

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
                let pods = try await CLIRuntime.make().kube.pods(target.machine, target.namespace)
                Output.print(pods, global) {
                    Output.table(["NAMESPACE", "NAME", "READY", "STATUS", "RESTARTS", "AGE", "IP", "NODE"], pods.map {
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
                let services = try await CLIRuntime.make().kube.services(target.machine, target.namespace)
                Output.print(services, global) {
                    Output.table(["NAMESPACE", "NAME", "TYPE", "CLUSTER-IP", "EXTERNAL-IP", "PORTS", "AGE"], services.map { service in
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
        @Option(name: [.customShort("m"), .long], help: "The machine (default: default).") var machine = "default"
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let names = try await CLIRuntime.make().kube.namespaces(machine)
                Output.print(names, global) { Output.table(["NAMESPACE"], names.map { [$0] }) }
            }
        }
    }

    public struct Logs: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "logs", abstract: "Print the log of a pod (stops after --limit lines or when the log goes quiet; --follow keeps going).")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "The pod.") public var pod: String
        @Option(name: [.customShort("m"), .long], help: "The machine (default: default).") var machine = "default"
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        @Option(name: [.customShort("c"), .long], help: "The container (default: the first).") var container: String?
        @Option(name: .long, help: "Stop after this many lines.") public var limit = 200
        @Flag(name: [.customShort("f"), .long], help: "Keep following until interrupted.") public var follow = false
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let stream = CLIRuntime.make().kube.logs(machine, namespace, pod, container)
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
        @Option(name: [.customShort("m"), .long], help: "The machine (default: default).") var machine = "default"
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                try await CLIRuntime.make().kube.delete(machine, kind, namespace, name)
                let result = DeleteResult(kind: kind.rawValue, namespace: namespace, name: name)
                Output.print(result, global) { "Deleted \(kind.rawValue) \(namespace)/\(name)" }
            }
        }
    }

    public struct Forward: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "forward", abstract: "Forward a local port to a service; prints the local address and keeps forwarding until interrupted.")
        @OptionGroup public var global: GlobalOptions
        @Argument(help: "The service.") public var service: String
        @Argument(help: "The service port.") var remotePort: Int
        @Option(name: [.customShort("m"), .long], help: "The machine (default: default).") var machine = "default"
        @Option(name: [.customShort("n"), .long], help: "The namespace (default: default).") public var namespace = "default"
        @Option(name: .long, help: "The local port (default: a free one).") public var localPort: Int?
        @Flag(name: .long, help: "Print the address and stop the forward again at once.") public var noWait = false
        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let kube = CLIRuntime.make().kube
                let forward = try await kube.portForward(machine, namespace, service, remotePort, localPort)
                Output.print(ForwardResult(forward), global) { "Forwarding \(forward.url) -> \(namespace)/\(service):\(remotePort)" }
                fflush(stdout)
                if noWait {
                    try await kube.stopPortForward(forward.id)
                    return
                }
                do {
                    while true { try await Task.sleep(for: .seconds(3600)) }
                } catch {
                    try? await kube.stopPortForward(forward.id)
                }
            }
        }
    }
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
