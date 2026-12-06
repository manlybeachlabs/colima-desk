import DeskKit
import Foundation
import Testing

@testable import DeskEngine

/// Scripted runner: records every call and answers from a closure.
final class KubeScriptedRunner: KubeCommandRunner, @unchecked Sendable {
    struct Call: Equatable {
        var executable: String
        var arguments: [String]
        var kubeconfig: String?
    }

    final class Command: KubeRunningCommand, @unchecked Sendable {
        let output: AsyncStream<KubeOutputLine>
        let status: Int32
        private let continuation: AsyncStream<KubeOutputLine>.Continuation
        private let lock = NSLock()
        private var ended = false
        var terminated: Bool { lock.withLock { ended } }

        init(lines: [KubeOutputLine], status: Int32 = 0, finish: Bool) {
            var holder: AsyncStream<KubeOutputLine>.Continuation!
            output = AsyncStream { holder = $0 }
            continuation = holder
            self.status = status
            for line in lines { continuation.yield(line) }
            if finish { continuation.finish() }
        }

        func wait() async -> Int32 {
            for await _ in output {}
            return status
        }

        func terminate() {
            lock.withLock { ended = true }
            continuation.finish()
        }

        /// kubectl exits by itself after saying `line` on stderr.
        func die(saying line: String) {
            continuation.yield(KubeOutputLine(stream: .stderr, text: line))
            continuation.finish()
        }
    }

    private let lock = NSLock()
    private var recorded: [Call] = []
    private var started: [Command] = []
    let answer: @Sendable (Call) -> (stdout: String, stderr: String, status: Int32)

    init(_ answer: @escaping @Sendable (Call) -> (stdout: String, stderr: String, status: Int32)) { self.answer = answer }

    var calls: [Call] { lock.withLock { recorded } }
    var commands: [Command] { lock.withLock { started } }

    func start(_ executable: String, _ arguments: [String], environment: [String: String]) throws -> any KubeRunningCommand {
        let call = Call(executable: executable, arguments: arguments, kubeconfig: environment["KUBECONFIG"])
        lock.withLock { recorded.append(call) }
        let reply = answer(call)
        var lines = reply.stdout.split(separator: "\n", omittingEmptySubsequences: false).filter { !$0.isEmpty }.map { KubeOutputLine(stream: .stdout, text: String($0)) }
        lines += reply.stderr.split(separator: "\n").map { KubeOutputLine(stream: .stderr, text: String($0)) }
        // A port-forward keeps running (no finish) until terminated.
        // A port-forward, and a command answering with status Int32.max, keep running until terminated.
        let finish = reply.status == Int32.max ? false : (!arguments.contains("port-forward") || reply.status != 0)
        let command = Command(lines: lines, status: reply.status == Int32.max ? 0 : reply.status, finish: finish)
        lock.withLock { started.append(command) }
        return command
    }
}

func kubeGolden(_ name: String) -> String {
    let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("KubeGolden/\(name)")
    return (try? String(contentsOf: url, encoding: .utf8)) ?? ""
}

private let kubectl = "/opt/homebrew/bin/kubectl"
private let colima = "/opt/homebrew/bin/colima"

private func adapter(kubectl path: String? = kubectl, colima colimaPath: String? = colima, kubeconfig: String? = "/tmp/kc", runner: KubeScriptedRunner,
                     timeout: Duration = .seconds(2)) -> KubectlAdapter {
    KubectlAdapter(kubectlPath: path, colimaPath: colimaPath, kubeconfig: kubeconfig, environment: ["PATH": "/usr/bin"], runner: runner, readyTimeout: timeout)
}

private func ok(_ stdout: String) -> @Sendable (KubeScriptedRunner.Call) -> (stdout: String, stderr: String, status: Int32) {
    { _ in (stdout, "", 0) }
}

@Suite struct KubeAdapterTests {
    @Test func S01_podsAllNamespaces() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("pods.json")))
        let pods = try await adapter(runner: runner).pods(context: "colima", namespace: nil)
        #expect(runner.calls.first?.arguments == ["--context", "colima", "get", "pods", "--all-namespaces", "-o", "json", "--request-timeout=20s"])
        #expect(pods.count == 4)
        let web = try #require(pods.first { $0.name == "web-1" })
        #expect(web.namespace == "default" && web.phase == "Running" && web.ready == 1 && web.total == 2 && web.restarts == 3)
        #expect(web.node == "colima" && web.ip == "10.42.0.9" && web.containers == ["nginx", "sidecar"] && web.labels == ["app": "web"])
        #expect(web.created == Date(timeIntervalSince1970: 1_796_457_600))
        #expect(pods.first { $0.name == "pending-1" }?.phase == "Pending")
    }

    @Test func S02_podsOneNamespace() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("pods.json")))
        _ = try await adapter(runner: runner).pods(context: "colima", namespace: "default")
        #expect(runner.calls.first?.arguments == ["--context", "colima", "get", "pods", "-n", "default", "-o", "json", "--request-timeout=20s"])
    }

    @Test func S03_podStates() async throws {
        let pods = try await adapter(runner: KubeScriptedRunner(ok(kubeGolden("pods.json")))).pods(context: "colima", namespace: nil)
        #expect(pods.first { $0.name == "crash-1" }?.phase == "CrashLoopBackOff")
        #expect(pods.first { $0.name == "crash-1" }?.restarts == 7)
        #expect(pods.first { $0.name == "old-1" }?.phase == "Terminating")
    }

    @Test func S04_services() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("services.json")))
        let services = try await adapter(runner: runner).services(context: "colima", namespace: nil)
        #expect(runner.calls.first?.arguments.prefix(4) == ["--context", "colima", "get", "services"])
        let web = try #require(services.first { $0.name == "web" })
        #expect(web.type == "NodePort" && web.clusterIP == "10.43.12.7" && web.selector == ["app": "web"])
        #expect(web.ports == [KubeServicePort(port: 80, targetPort: "8080", nodePort: 30080)])
        let traefik = try #require(services.first { $0.name == "traefik" })
        #expect(traefik.externalIP == "192.168.5.15" && traefik.ports.first?.targetPort == "web" && traefik.ports.first?.name == "web")
        #expect(services.first { $0.name == "kube-dns" }?.ports.first?.proto == "UDP")
    }

    @Test func S05_namespaces() async throws {
        let names = try await adapter(runner: KubeScriptedRunner(ok(kubeGolden("namespaces.json")))).namespaces(context: "colima")
        #expect(names == ["default", "kube-system", "shop"])
    }

    @Test func S06_logsFollow() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("logs.txt")))
        var lines: [LogLine] = []
        for try await line in adapter(runner: runner).logs(context: "colima", namespace: "default", pod: "web-1", container: "nginx") { lines.append(line) }
        #expect(runner.calls.first?.arguments == ["--context", "colima", "logs", "-f", "--timestamps", "-n", "default", "--tail=200", "web-1", "-c", "nginx"])
        #expect(lines.map(\.text) == ["listening on :80", "GET / 200", "no timestamp line"])
        #expect(lines[0].time != nil && lines[1].time == Date(timeIntervalSince1970: 1_796_457_602) && lines[2].time == nil)
    }

    @Test func S06_logsStopTerminatesKubectl() async throws {
        let runner = KubeScriptedRunner { _ in ("2026-12-05T10:00:00.000000000Z first\n2026-12-05T10:00:01.000000000Z second", "", Int32.max) }
        var seen: [String] = []
        for try await line in adapter(runner: runner).logs(context: "colima", namespace: "default", pod: "web-1", container: nil) {
            seen.append(line.text)
            break // the person stops reading while the log still follows
        }
        #expect(seen == ["first"])
        try await waitUntil { runner.commands.first?.terminated == true }
    }

    /// Stopping at once, before kubectl started, must not leave `kubectl logs -f` running.
    @Test func S06_logsStoppedBeforeStartDoesNotLeak() async throws {
        let runner = KubeScriptedRunner { _ in ("x", "", Int32.max) }
        let kube = adapter(runner: runner)
        for _ in 0..<50 {
            let stream = kube.logs(context: "colima", namespace: "default", pod: "web-1", container: nil)
            var iterator = Optional(stream.makeAsyncIterator())
            iterator = nil // the consumer is gone right away
            _ = iterator
        }
        try await Task.sleep(for: .milliseconds(300))
        #expect(runner.commands.allSatisfy { $0.terminated })
    }

    @Test func S06_logsTailAndPreviousAndStderr() async throws {
        let runner = KubeScriptedRunner { _ in ("2026-12-05T10:00:00.000000000Z only", "Defaulted container \"nginx\" out of: nginx, sidecar", 0) }
        var lines: [String] = []
        for try await line in adapter(runner: runner).logs(context: "colima", namespace: "default", pod: "web-1", container: nil, tail: 3, previous: false) { lines.append(line.text) }
        #expect(runner.calls.first?.arguments == ["--context", "colima", "logs", "-f", "--timestamps", "-n", "default", "--tail=3", "web-1"])
        #expect(lines == ["only"]) // kubectl's own notice is not a log line
        for try await _ in adapter(runner: runner).logs(context: "colima", namespace: "default", pod: "crash-1", container: nil, tail: nil, previous: true) {}
        #expect(runner.calls.last?.arguments == ["--context", "colima", "logs", "--previous", "--timestamps", "-n", "default", "crash-1"])
    }

    @Test func S06_logsPodNotFound() async {
        let runner = KubeScriptedRunner { _ in ("", "Error from server (NotFound): pods \"nope\" not found", 1) }
        await #expect { for try await _ in adapter(runner: runner).logs(context: "colima", namespace: "default", pod: "nope", container: nil) {} } throws: {
            let error = $0 as? DeskError
            return error?.message == "No pod nope in default" && error?.recovery?.contains("cdesk kube pods") == true
        }
    }

    @Test func S07_deletePod() async throws {
        let runner = KubeScriptedRunner(ok("pod \"web-1\" deleted"))
        try await adapter(runner: runner).delete(context: "colima", kind: .pod, namespace: "default", name: "web-1")
        #expect(runner.calls.map(\.arguments) == [["--context", "colima", "delete", "pod", "web-1", "-n", "default", "--request-timeout=20s"]])
    }

    @Test func S08_deleteService() async throws {
        let runner = KubeScriptedRunner(ok("service \"web\" deleted"))
        try await adapter(runner: runner).delete(context: "colima", kind: .service, namespace: "default", name: "web")
        #expect(runner.calls.map(\.arguments) == [["--context", "colima", "delete", "service", "web", "-n", "default", "--request-timeout=20s"]])
    }

    @Test func S09_contextAndKubeconfig() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("namespaces.json")))
        _ = try await adapter(kubeconfig: "/tmp/dk/kubeconfig", runner: runner).namespaces(context: "colima-work")
        #expect(runner.calls.first?.executable == kubectl)
        #expect(runner.calls.first?.arguments.prefix(2) == ["--context", "colima-work"])
        #expect(runner.calls.first?.kubeconfig == "/tmp/dk/kubeconfig")
    }

    @Test func S10_contextToMachine() {
        #expect(KubectlAdapter.machine(ofContext: "colima") == "default")
        #expect(KubectlAdapter.machine(ofContext: "colima-work") == "work")
        #expect(KubectlAdapter.context(ofMachine: "default") == "colima")
        #expect(KubectlAdapter.context(ofMachine: "work") == "colima-work")
    }

    @Test func S11_portForwardUrl() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8080 -> 80\nForwarding from [::1]:8080 -> 80"))
        let kube = adapter(runner: runner)
        let forward = try await kube.portForward(context: "colima-work", namespace: "default", service: "web", remotePort: 80, localPort: 8080)
        #expect(runner.calls.first?.arguments == ["--context", "colima-work", "port-forward", "-n", "default", "service/web", "8080:80"])
        #expect(forward.url == "http://localhost:8080" && forward.machine == "work" && forward.remotePort == 80 && forward.service == "web")
        #expect(await kube.portForwards() == [forward])
    }

    @Test func S12_freePort() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:1 -> 80"))
        let forward = try await adapter(runner: runner).portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: nil)
        #expect(forward.localPort > 1023)
        #expect(runner.calls.first?.arguments.last == "\(forward.localPort):80")
    }

    @Test func S13_stopForward() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8081 -> 80"))
        let kube = adapter(runner: runner)
        let forward = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8081)
        try await kube.stopPortForward(forward.id)
        #expect(runner.commands.first?.terminated == true)
        #expect(await kube.portForwards().isEmpty)
        await #expect(throws: DeskError.self) { try await kube.stopPortForward(forward.id) }
    }

    @Test func S14_sshFallback() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("pods.json")))
        let kube = adapter(kubectl: nil, runner: runner)
        _ = try await kube.pods(context: "colima-work", namespace: "default")
        #expect(runner.calls.first?.executable == colima)
        #expect(runner.calls.first?.arguments == ["ssh", "-p", "work", "--", "sudo", "k3s", "kubectl", "get", "pods", "-n", "default", "-o", "json", "--request-timeout=20s"])
        _ = try await kube.namespaces(context: "colima")
        #expect(runner.calls.last?.arguments == ["ssh", "--", "sudo", "k3s", "kubectl", "get", "namespaces", "-o", "json", "--request-timeout=20s"])
        try await kube.delete(context: "colima", kind: .pod, namespace: "default", name: "web-1")
        #expect(runner.calls.last?.arguments == ["ssh", "--", "sudo", "k3s", "kubectl", "delete", "pod", "web-1", "-n", "default", "--request-timeout=20s"])
        let logs = runner.commands.count
        for try await _ in kube.logs(context: "colima-work", namespace: "default", pod: "web-1", container: nil, tail: 5, previous: false) {}
        #expect(runner.commands.count == logs + 1)
        #expect(runner.calls.last?.arguments == ["ssh", "-p", "work", "--", "sudo", "k3s", "kubectl", "logs", "-f", "--timestamps", "-n", "default", "--tail=5", "web-1"])
    }

    @Test func S15_forwardNeedsKubectl() async {
        let kube = adapter(kubectl: nil, runner: KubeScriptedRunner(ok("")))
        await #expect { try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: nil) } throws: {
            ($0 as? DeskError)?.code == .kubectlMissing
        }
    }

    @Test func S16_nothingInstalled() async {
        let kube = adapter(kubectl: nil, colima: nil, runner: KubeScriptedRunner(ok("")))
        await #expect { try await kube.pods(context: "colima", namespace: nil) } throws: {
            let error = $0 as? DeskError
            return error?.code == .kubectlMissing && error?.recovery?.contains("brew install kubectl") == true
        }
    }

    @Test func S17_contextMissing() async {
        let runner = KubeScriptedRunner { _ in ("", "error: context \"colima-work\" does not exist", 1) }
        await #expect { try await adapter(runner: runner).pods(context: "colima-work", namespace: nil) } throws: {
            let error = $0 as? DeskError
            return error?.code == .kubernetesOff && error?.message == "Kubernetes is off on work" && error?.recovery?.contains("cdesk machines edit work --kubernetes") == true
        }
    }

    // m3-rev-5-09: kubectl's own "error: " is not repeated, and a wrong port says where to look.
    @Test func S18_wrongPortReadsWell() async {
        let runner = KubeScriptedRunner { _ in ("", "error: Service web does not have a service port 9999", 1) }
        await #expect { try await adapter(runner: runner).pods(context: "colima", namespace: nil) } throws: {
            let error = $0 as? DeskError
            return error?.message == "Service web does not have a service port 9999" && error?.recovery == "See the service's ports: cdesk kube services"
        }
    }

    @Test func S18_unreachable() async {
        let runner = KubeScriptedRunner { _ in ("", "The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port?", 1) }
        await #expect { try await adapter(runner: runner).pods(context: "colima", namespace: nil) } throws: {
            let error = $0 as? DeskError
            return error?.code == .commandFailed && error?.message.contains("was refused") == true
        }
    }

    @Test func S11_forwardToAPod() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8082 -> 80"))
        _ = try await adapter(runner: runner).portForward(context: "colima", namespace: "default", service: "pod/web-1", remotePort: 80, localPort: 8082)
        #expect(runner.calls.first?.arguments == ["--context", "colima", "port-forward", "-n", "default", "pod/web-1", "8082:80"])
    }

    @Test func S11_readinessTimeout() async {
        let runner = KubeScriptedRunner(ok("")) // port-forward that never says "Forwarding from"
        await #expect { try await adapter(runner: runner, timeout: .milliseconds(100)).portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8083) } throws: {
            ($0 as? DeskError)?.code == .timeout
        }
        #expect(runner.commands.first?.terminated == true)
    }

    @Test func S11_portInUse() async {
        let runner = KubeScriptedRunner { _ in ("", "error: unable to listen on port 8084: Listeners failed to create with the following errors: [unable to create listener: Error listen tcp4 127.0.0.1:8084: bind: address already in use]", 1) }
        await #expect { try await adapter(runner: runner).portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8084) } throws: {
            let error = $0 as? DeskError
            return error?.code == .commandFailed && error?.message.contains("address already in use") == true
        }
    }

    @Test func S20_forwardThatDies() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8085 -> 80"))
        let kube = adapter(runner: runner)
        let forward = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8085)
        #expect(await kube.portForwards() == [forward])
        runner.commands.first?.die(saying: "error: lost connection to pod")
        try await waitUntil { await kube.portForwards().isEmpty }
        #expect(await kube.portForwardFailure(forward.id) == "error: lost connection to pod")
        try await kube.stopPortForward(forward.id) // stopping what already ended is fine
        #expect(await kube.portForwardFailure(forward.id) == nil)
    }

    @Test func S20_stoppedForwardIsNotAFailure() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8086 -> 80"))
        let kube = adapter(runner: runner)
        let forward = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8086)
        try await kube.stopPortForward(forward.id)
        try await Task.sleep(for: .milliseconds(100))
        #expect(await kube.portForwardFailure(forward.id) == nil)
    }

    @Test func S21_stopAllForwards() async throws {
        let runner = KubeScriptedRunner(ok("Forwarding from 127.0.0.1:8087 -> 80"))
        let kube = adapter(runner: runner)
        _ = try await kube.portForward(context: "colima", namespace: "default", service: "web", remotePort: 80, localPort: 8087)
        _ = try await kube.portForward(context: "colima", namespace: "default", service: "api", remotePort: 3000, localPort: 8088)
        await kube.stopAllPortForwards()
        #expect(runner.commands.allSatisfy { $0.terminated })
        #expect(await kube.portForwards().isEmpty)
    }

    @Test func S22_callDeadline() async {
        let runner = KubeScriptedRunner { _ in ("", "", Int32.max) } // kubectl that never answers
        let kube = KubectlAdapter(kubectlPath: kubectl, colimaPath: colima, kubeconfig: "/tmp/kc", environment: ["PATH": "/usr/bin"], runner: runner,
                                  readyTimeout: .seconds(1), callTimeout: .milliseconds(100))
        await #expect { try await kube.pods(context: "colima", namespace: nil) } throws: { ($0 as? DeskError)?.code == .timeout }
        #expect(runner.commands.first?.terminated == true)
    }

    @Test func S22_readsCarryARequestTimeout() async throws {
        let runner = KubeScriptedRunner(ok(kubeGolden("namespaces.json")))
        _ = try await adapter(runner: runner).namespaces(context: "colima")
        #expect(runner.calls.first?.arguments.contains("--request-timeout=20s") == true)
    }

    @Test func S23_pinnedRunNeverFindsHomebrewKubectl() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("dk-s23-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        // Pinned, nothing on PATH: Homebrew's kubectl (present on many Macs) must not be picked.
        let none = KubectlAdapter.discover(environment: ["PATH": dir.path, "DESK_NO_DEFAULT_COLIMA": "1"])
        #expect(none.kubectlPath == nil)
        // Pinned, a kubectl on PATH: that one is used.
        let tool = dir.appendingPathComponent("kubectl")
        FileManager.default.createFile(atPath: tool.path, contents: Data("#!/bin/sh\n".utf8), attributes: [.posixPermissions: 0o755])
        let found = KubectlAdapter.discover(environment: ["PATH": dir.path, "COLIMA_PATH": "/nonexistent/colima"])
        #expect(found.kubectlPath == tool.path)
    }

    @Test func S26_topReadsCpuAndMemory() async throws {
        let runner = KubeScriptedRunner(ok("web-1   3m   12Mi"))
        let answer = try await adapter(runner: runner).top(context: "colima", namespace: "default", pod: "web-1")
        #expect(answer == .usage(cpuMillicores: 3, memoryBytes: 12 << 20))
        #expect(runner.calls.first?.arguments.starts(with: ["--context", "colima", "top", "pod", "web-1", "-n", "default", "--no-headers"]) == true)
        #expect(KubeParsing.millicores("1") == 1000 && KubeParsing.millicores("250000000n") == 250 && KubeParsing.bytes("1Gi") == 1 << 30)
    }

    @Test func S26_topWithoutMetricsServerIsCalm() async throws {
        let none = KubeScriptedRunner { _ in ("", "error: Metrics API not available", 1) }
        #expect(try await adapter(runner: none).top(context: "colima", namespace: "default", pod: "web-1") == .noMetricsServer)
        let notYet = KubeScriptedRunner { _ in ("", "error: metrics not available yet", 1) }
        #expect(try await adapter(runner: notYet).top(context: "colima", namespace: "default", pod: "web-1") == .notYet)
        let other = KubeScriptedRunner { _ in ("", "The connection to the server 127.0.0.1:6443 was refused", 1) }
        await #expect(throws: DeskError.self) { try await adapter(runner: other).top(context: "colima", namespace: "default", pod: "web-1") }
    }

    @Test func S27_execOpensAShellInThePod() {
        #expect(KubectlAdapter.execArguments(namespace: "shop", pod: "db-0", container: nil)
            == ["exec", "-it", "db-0", "-n", "shop", "--", "sh", "-c", "command -v bash >/dev/null 2>&1 && exec bash || exec sh"])
        #expect(KubectlAdapter.execArguments(namespace: "shop", pod: "db-0", container: "db").contains("-c"))
    }

    @Test func S08_deleteNotFoundSaysWhat() async {
        let runner = KubeScriptedRunner { _ in ("", "Error from server (NotFound): services \"nope\" not found", 1) }
        await #expect { try await adapter(runner: runner).delete(context: "colima", kind: .service, namespace: "default", name: "nope") } throws: {
            ($0 as? DeskError)?.message == "No service nope in default"
        }
    }
}

/// Polls until `condition` holds (2 s at most).
func waitUntil(_ condition: @Sendable () async -> Bool) async throws {
    for _ in 0..<100 {
        if await condition() { return }
        try await Task.sleep(for: .milliseconds(20))
    }
    Issue.record("condition did not hold in time")
}
