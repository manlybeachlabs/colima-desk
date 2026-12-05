import DeskKit
import Foundation

/// `KubePort` over `kubectl` on the machine's context (`colima` or `colima-<profile>`) and KUBECONFIG.
/// Without kubectl on the Mac, reads and deletes go through `colima ssh -- sudo k3s kubectl`; port-forward needs kubectl on the Mac.
public actor KubectlAdapter: KubePort {
    nonisolated public let kubectlPath: String?
    nonisolated public let colimaPath: String?
    nonisolated public let kubeconfig: String?
    private let environment: [String: String]
    private let runner: any KubeCommandRunner
    private let readyTimeout: Duration
    private var forwards: [String: Forward] = [:]

    private struct Forward {
        var info: PortForward
        var command: any KubeRunningCommand
    }

    public init(kubectlPath: String?, colimaPath: String?, kubeconfig: String? = nil, environment: [String: String] = ProcessInfo.processInfo.environment,
                runner: any KubeCommandRunner = SystemKubeRunner(), readyTimeout: Duration = .seconds(15)) {
        self.kubectlPath = kubectlPath
        self.colimaPath = colimaPath
        self.kubeconfig = kubeconfig
        self.environment = environment
        self.runner = runner
        self.readyTimeout = readyTimeout
    }

    /// Finds kubectl and colima on PATH and Homebrew's folders; KUBECONFIG from the environment.
    public static func discover(environment: [String: String] = ProcessInfo.processInfo.environment, colimaPath: String? = nil,
                                runner: any KubeCommandRunner = SystemKubeRunner()) -> KubectlAdapter {
        var folders = (environment["PATH"] ?? "").split(separator: ":").map(String.init)
        folders += ["/opt/homebrew/bin", "/usr/local/bin"]
        func find(_ name: String) -> String? {
            folders.map { "\($0)/\(name)" }.first { FileManager.default.isExecutableFile(atPath: $0) }
        }
        return KubectlAdapter(kubectlPath: find("kubectl"), colimaPath: colimaPath ?? find("colima"), kubeconfig: environment["KUBECONFIG"],
                              environment: environment, runner: runner)
    }

    // MARK: names

    /// `colima` -> `default`, `colima-work` -> `work`; another context keeps its name.
    public static func machine(ofContext context: String) -> String {
        if context == "colima" { return "default" }
        if context.hasPrefix("colima-") { return String(context.dropFirst("colima-".count)) }
        return context
    }

    /// The Kubernetes context of a machine.
    public static func context(ofMachine machine: String) -> String {
        machine == "default" ? "colima" : "colima-\(machine)"
    }

    // MARK: invocation

    struct Invocation: Equatable {
        var executable: String
        var arguments: [String]
        var environment: [String: String]
    }

    func invocation(context: String, _ arguments: [String]) throws -> Invocation {
        var env = environment
        if let kubectlPath {
            if let kubeconfig { env["KUBECONFIG"] = kubeconfig }
            return Invocation(executable: kubectlPath, arguments: ["--context", context] + arguments, environment: env)
        }
        guard let colimaPath, context == "colima" || context.hasPrefix("colima-") else { throw Self.kubectlMissing }
        let machine = Self.machine(ofContext: context)
        let profile = machine == "default" ? [] : ["-p", machine]
        return Invocation(executable: colimaPath, arguments: ["ssh"] + profile + ["--", "sudo", "k3s", "kubectl"] + arguments, environment: env)
    }

    static let kubectlMissing = DeskError(.kubectlMissing, "kubectl is not installed", recovery: "Install it with Homebrew: brew install kubectl")

    private func execute(context: String, _ arguments: [String]) async throws -> String {
        let call = try invocation(context: context, arguments)
        let result = try await runner.run(call.executable, call.arguments, environment: call.environment)
        guard result.status == 0 else { throw Self.error(result.stderr, context: context) }
        return result.stdout
    }

    static func error(_ stderr: String, context: String) -> DeskError {
        let text = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = text.lowercased()
        let machine = machine(ofContext: context)
        if (lower.contains("context") && (lower.contains("does not exist") || lower.contains("not found"))) || lower.contains("no context exists") {
            return DeskError(.kubernetesOff, "Kubernetes is off on \(machine)", recovery: "Turn on Kubernetes in the machine's settings")
        }
        if lower.contains("is not running") {
            return .machineNotRunning(machine)
        }
        return DeskError(.commandFailed, text.isEmpty ? "kubectl failed" : text, recovery: lower.contains("connect") ? "Check that the machine is running and Kubernetes is on" : nil)
    }

    // MARK: reads

    public func namespaces(context: String) async throws -> [String] {
        try KubeParsing.namespaces(try await execute(context: context, ["get", "namespaces", "-o", "json"]))
    }

    public func pods(context: String, namespace: String?) async throws -> [Pod] {
        try KubeParsing.pods(try await execute(context: context, ["get", "pods"] + Self.scope(namespace) + ["-o", "json"]))
    }

    public func services(context: String, namespace: String?) async throws -> [KubeService] {
        try KubeParsing.services(try await execute(context: context, ["get", "services"] + Self.scope(namespace) + ["-o", "json"]))
    }

    static func scope(_ namespace: String?) -> [String] {
        namespace.map { ["-n", $0] } ?? ["--all-namespaces"]
    }

    // MARK: logs

    public nonisolated func logs(context: String, namespace: String, pod: String, container: String?) -> AsyncThrowingStream<LogLine, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    var arguments = ["logs", "-f", "--timestamps", "-n", namespace, pod]
                    if let container { arguments += ["-c", container] }
                    let call = try await self.invocation(context: context, arguments)
                    let command = try self.runner.start(call.executable, call.arguments, environment: call.environment)
                    continuation.onTermination = { _ in command.terminate() }
                    var errors: [String] = []
                    for await line in command.output {
                        if line.stream == .stderr { errors.append(line.text) }
                        continuation.yield(KubeParsing.logLine(line.text, stream: line.stream))
                    }
                    let status = await command.wait()
                    if status != 0 && !Task.isCancelled { throw Self.error(errors.joined(separator: "\n"), context: context) }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            let previous = continuation.onTermination
            continuation.onTermination = { reason in
                previous?(reason)
                task.cancel()
            }
        }
    }

    // MARK: delete

    public func delete(context: String, kind: KubeObjectKind, namespace: String, name: String) async throws {
        _ = try await execute(context: context, ["delete", kind.rawValue, name, "-n", namespace])
    }

    // MARK: port forward

    public func portForward(context: String, namespace: String, service: String, remotePort: Int, localPort: Int?) async throws -> PortForward {
        guard kubectlPath != nil else {
            throw DeskError(.kubectlMissing, "Port forwarding needs kubectl on this Mac", recovery: "Install it with Homebrew: brew install kubectl")
        }
        let local = try localPort ?? freeLocalPort()
        let call = try invocation(context: context, ["port-forward", "-n", namespace, "service/\(service)", "\(local):\(remotePort)"])
        let command = try runner.start(call.executable, call.arguments, environment: call.environment)
        let ready = readyTimeout
        let failure: String? = await withTaskGroup(of: String?.self) { group in
            group.addTask {
                var errors: [String] = []
                for await line in command.output {
                    if line.text.contains("Forwarding from") { return nil }
                    if line.stream == .stderr { errors.append(line.text) }
                }
                return errors.joined(separator: "\n")
            }
            group.addTask {
                try? await Task.sleep(for: ready)
                return "kubectl did not start forwarding in time"
            }
            let first = await group.next() ?? nil
            group.cancelAll()
            return first
        }
        if let failure {
            command.terminate()
            throw failure.hasPrefix("kubectl did not") ? DeskError(.timeout, failure) : Self.error(failure, context: context)
        }
        let forward = PortForward(id: UUID().uuidString, machine: Self.machine(ofContext: context), namespace: namespace, service: service, localPort: local, remotePort: remotePort)
        forwards[forward.id] = Forward(info: forward, command: command)
        return forward
    }

    public func stopPortForward(_ id: String) async throws {
        guard let entry = forwards.removeValue(forKey: id) else {
            throw DeskError(.invalidInput, "No port forward with that id")
        }
        entry.command.terminate()
        _ = await entry.command.wait()
    }

    /// The forwards started by this adapter that still run.
    public func portForwards() -> [PortForward] {
        forwards.values.map(\.info).sorted { $0.localPort < $1.localPort }
    }
}
