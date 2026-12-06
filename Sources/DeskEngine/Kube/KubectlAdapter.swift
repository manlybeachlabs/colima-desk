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
    private let callTimeout: Duration
    private var forwards: [String: Forward] = [:]
    /// Why forwards that died on their own ended (kubectl's last lines), until someone asks or stops them.
    private var failures: [String: String] = [:]
    private var starting: Set<String> = []
    private var endedWhileStarting: [String: String] = [:]

    private struct Forward {
        var info: PortForward
        var command: any KubeRunningCommand
    }

    public init(kubectlPath: String?, colimaPath: String?, kubeconfig: String? = nil, environment: [String: String] = ProcessInfo.processInfo.environment,
                runner: any KubeCommandRunner = SystemKubeRunner(), readyTimeout: Duration = .seconds(15), callTimeout: Duration = .seconds(30)) {
        self.kubectlPath = kubectlPath
        self.colimaPath = colimaPath
        self.kubeconfig = kubeconfig
        self.environment = environment
        self.runner = runner
        self.readyTimeout = readyTimeout
        self.callTimeout = callTimeout
    }

    /// Finds kubectl and colima on PATH and Homebrew's folders; KUBECONFIG from the environment.
    /// When the environment pins the tools (dev and test runs: COLIMA_PATH or DESK_NO_DEFAULT_COLIMA=1), Homebrew's folders
    /// are not tried, so a fake run never reaches a real kubectl.
    public static func discover(environment: [String: String] = ProcessInfo.processInfo.environment, colimaPath: String? = nil,
                                runner: any KubeCommandRunner = SystemKubeRunner()) -> KubectlAdapter {
        var folders = (environment["PATH"] ?? "").split(separator: ":").map(String.init)
        if !ColimaPathLocator.noDefaultColima(environment) { folders += ColimaPathLocator.homebrewFolders }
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

    /// How long a read or delete may take on the API server (kubectl waits for ever by default).
    static let requestTimeout = "--request-timeout=20s"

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

    /// Runs kubectl to its end; kills it and fails with `.timeout` when it takes longer than `callTimeout`.
    private func execute(context: String, _ arguments: [String]) async throws -> String {
        let call = try invocation(context: context, arguments + [Self.requestTimeout])
        let command = try runner.start(call.executable, call.arguments, environment: call.environment)
        let limit = callTimeout
        let result: KubeCommandResult? = await withTaskGroup(of: KubeCommandResult?.self) { group in
            group.addTask {
                var out: [String] = [], err: [String] = []
                for await line in command.output {
                    if line.stream == .stdout { out.append(line.text) } else { err.append(line.text) }
                }
                let status = await command.wait()
                return KubeCommandResult(status: status, stdout: out.joined(separator: "\n"), stderr: err.joined(separator: "\n"))
            }
            group.addTask {
                try? await Task.sleep(for: limit)
                command.terminate()
                return nil
            }
            let first = await group.next() ?? nil
            group.cancelAll()
            if first == nil { _ = await group.next() }
            return first
        }
        guard let result else {
            throw DeskError(.timeout, "kubectl did not answer in time", recovery: "Check that the machine is running and Kubernetes is on")
        }
        guard result.status == 0 else { throw Self.error(result.stderr, context: context) }
        return result.stdout
    }

    static func error(_ stderr: String, context: String) -> DeskError {
        var text = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        // kubectl says "error: ..."; the app adds its own "error:" in front.
        if text.lowercased().hasPrefix("error: ") { text = String(text.dropFirst(7)) }
        let lower = text.lowercased()
        let machine = machine(ofContext: context)
        if (lower.contains("context") && (lower.contains("does not exist") || lower.contains("not found"))) || lower.contains("no context exists") {
            return DeskError(.kubernetesOff, "Kubernetes is off on \(machine)", recovery: "Turn Kubernetes on: cdesk machines edit \(machine) --kubernetes")
        }
        if lower.contains("is not running") {
            return .machineNotRunning(machine)
        }
        if lower.contains("does not have a service port") {
            return DeskError(.commandFailed, text, recovery: "See the service's ports: cdesk kube services")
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
        logs(context: context, namespace: namespace, pod: pod, container: container, tail: Self.defaultTail, previous: false)
    }

    /// Lines a log replays when the caller names no limit (a long-lived pod would otherwise stream its whole history).
    public static let defaultTail = 200

    public nonisolated func logs(context: String, namespace: String, pod: String, container: String?, tail: Int?, previous: Bool) -> AsyncThrowingStream<LogLine, any Error> {
        AsyncThrowingStream { continuation in
            let box = CommandBox()
            let task = Task {
                do {
                    // A previous container has ended: nothing to follow.
                    var arguments = ["logs", previous ? "--previous" : "-f", "--timestamps", "-n", namespace]
                    if let tail { arguments.append("--tail=\(tail)") }
                    arguments.append(pod)
                    if let container { arguments += ["-c", container] }
                    let call = try await self.invocation(context: context, arguments)
                    try Task.checkCancellation()
                    let command = try self.runner.start(call.executable, call.arguments, environment: call.environment)
                    guard box.set(command) else { return }
                    var errors: [String] = []
                    for await line in command.output {
                        // kubectl's stderr is its own talk (errors, `Defaulted container ...`), not a line of the pod's log.
                        if line.stream == .stderr { errors.append(line.text); continue }
                        continuation.yield(KubeParsing.logLine(line.text, stream: line.stream))
                    }
                    let status = await command.wait()
                    if status != 0 && !Task.isCancelled { throw Self.logError(errors, context: context, namespace: namespace, pod: pod) }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in
                box.cancel()
                task.cancel()
            }
        }
    }

    /// kubectl's complaint about a pod that is not there, as a short sentence with a next step.
    static func logError(_ stderr: [String], context: String, namespace: String, pod: String) -> DeskError {
        let text = stderr.filter { !$0.hasPrefix("Defaulted container") }.joined(separator: "\n")
        if text.contains("(NotFound)") { return notFound("pod", pod, namespace: namespace) }
        return error(text, context: context)
    }

    static func notFound(_ kind: String, _ name: String, namespace: String) -> DeskError {
        DeskError(.commandFailed, "No \(kind) \(name) in \(namespace)", recovery: "List them with: cdesk kube \(kind)s -n \(namespace)")
    }

    // MARK: delete

    public func delete(context: String, kind: KubeObjectKind, namespace: String, name: String) async throws {
        do {
            _ = try await execute(context: context, ["delete", kind.rawValue, name, "-n", namespace])
        } catch let failure as DeskError where failure.code == .commandFailed && failure.message.contains("(NotFound)") {
            throw Self.notFound(kind.rawValue, name, namespace: namespace)
        }
    }

    // MARK: exec and top

    /// The pod's shell: `kubectl exec -it <pod> -n <ns> [-c <container>] -- sh -c <bash, else sh>` in a pseudo terminal.
    public func exec(context: String, namespace: String, pod: String, container: String?, size: TerminalSize) async throws -> any TerminalSession {
        let call = try invocation(context: context, Self.execArguments(namespace: namespace, pod: pod, container: container))
        return try PTYSession(executable: URL(fileURLWithPath: call.executable), arguments: call.arguments, environment: call.environment, size: size)
    }

    /// The arguments after the context of the pod's shell.
    static func execArguments(namespace: String, pod: String, container: String?) -> [String] {
        ["exec", "-it", pod, "-n", namespace] + (container.map { ["-c", $0] } ?? [])
            + ["--", "sh", "-c", "command -v bash >/dev/null 2>&1 && exec bash || exec sh"]
    }

    /// `kubectl top pod <pod> -n <ns> --no-headers`: the figures, `.noMetricsServer` when the cluster has no metrics API, `.notYet` when
    /// metrics-server has no sample of the pod yet.
    public func top(context: String, namespace: String, pod: String) async throws -> PodMetrics {
        do {
            return KubeParsing.top(try await execute(context: context, ["top", "pod", pod, "-n", namespace, "--no-headers"])) ?? .notYet
        } catch let failure as DeskError where failure.code == .commandFailed {
            if let answer = KubeParsing.topFailure(failure.message) { return answer }
            throw failure
        }
    }

    // MARK: port forward

    public func portForward(context: String, namespace: String, service: String, remotePort: Int, localPort: Int?) async throws -> PortForward {
        guard kubectlPath != nil else {
            throw DeskError(.kubectlMissing, "Port forwarding needs kubectl on this Mac", recovery: "Install it with Homebrew: brew install kubectl")
        }
        let local = try localPort ?? freeLocalPort()
        // `pod/NAME` forwards to a pod; a bare name is a service.
        let target = service.contains("/") ? service : "service/\(service)"
        let call = try invocation(context: context, ["port-forward", "-n", namespace, target, "\(local):\(remotePort)"])
        let command = try runner.start(call.executable, call.arguments, environment: call.environment)
        let id = UUID().uuidString
        starting.insert(id)
        // One reader owns the output for the whole life of the forward: it reports "Forwarding from" (ready), keeps the pipes drained
        // (kubectl prints a line per connection) and notices the end of kubectl.
        let (ready, readyReport) = AsyncStream<String?>.makeStream()
        Task {
            var last: [String] = []
            var isReady = false
            for await line in command.output {
                if !isReady && line.text.contains("Forwarding from") {
                    isReady = true
                    readyReport.yield(nil)
                }
                last.append(line.text)
                if last.count > 10 { last.removeFirst() }
            }
            let status = await command.wait()
            let said = last.filter { !$0.hasPrefix("Forwarding from") && !$0.hasPrefix("Handling connection") }.joined(separator: "\n")
            if !isReady { readyReport.yield(said.isEmpty ? "kubectl port-forward ended (status \(status))" : said) }
            readyReport.finish()
            await self.forwardEnded(id, status: status, said: said)
        }
        let limit = readyTimeout
        let failure: String? = await withTaskGroup(of: String?.self) { group in
            group.addTask {
                for await report in ready { return report }
                return "kubectl port-forward ended"
            }
            group.addTask {
                try? await Task.sleep(for: limit)
                return "kubectl did not start forwarding in time"
            }
            let first = await group.next() ?? nil
            group.cancelAll()
            return first
        }
        if let failure {
            starting.remove(id)
            command.terminate()
            throw failure.hasPrefix("kubectl did not") ? DeskError(.timeout, failure) : Self.error(failure, context: context)
        }
        let forward = PortForward(id: id, machine: Self.machine(ofContext: context), namespace: namespace, service: service, localPort: local, remotePort: remotePort)
        starting.remove(id)
        if let said = endedWhileStarting.removeValue(forKey: id) {
            // kubectl died between "Forwarding from" and here.
            failures[id] = said
            throw Self.error(said, context: context)
        }
        forwards[id] = Forward(info: forward, command: command)
        return forward
    }

    /// kubectl of a forward exited: drop the forward unless it was stopped on purpose, and keep what kubectl said.
    private func forwardEnded(_ id: String, status: Int32, said: String) {
        let text = said.isEmpty ? "kubectl port-forward ended (status \(status))" : said
        if forwards.removeValue(forKey: id) != nil {
            failures[id] = text
        } else if starting.contains(id) {
            endedWhileStarting[id] = text
        }
    }

    public func portForwardFailure(_ id: String) async -> String? { failures[id] }


    public func stopAllPortForwards() async {
        for id in Array(forwards.keys) { try? await stopPortForward(id) }
    }

    public func stopPortForward(_ id: String) async throws {
        if failures.removeValue(forKey: id) != nil { return } // it ended by itself already
        guard let entry = forwards.removeValue(forKey: id) else {
            throw DeskError(.invalidInput, "No port forward with that id")
        }
        entry.command.terminate()
        _ = await entry.command.wait()
    }

    /// The forwards started by this adapter that still run.
    public func portForwards() async -> [PortForward] {
        forwards.values.map(\.info).sorted { $0.localPort < $1.localPort }
    }
}

/// The command of a log stream, kept so the one termination handler can stop it whether it started before or after the consumer left.
final class CommandBox: @unchecked Sendable {
    private let lock = NSLock()
    private var command: (any KubeRunningCommand)?
    private var cancelled = false

    /// False (and the command is terminated) when the consumer already left.
    func set(_ command: any KubeRunningCommand) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if cancelled {
            command.terminate()
            return false
        }
        self.command = command
        return true
    }

    func cancel() {
        lock.lock()
        cancelled = true
        let running = command
        lock.unlock()
        running?.terminate()
    }
}
