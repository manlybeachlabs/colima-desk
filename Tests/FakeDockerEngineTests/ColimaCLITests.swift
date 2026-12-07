import CryptoKit
import Foundation
import Testing

/// fake-colima and fake-kubectl as processes, in private homes.
@Suite(.timeLimit(.minutes(1))) struct ColimaCLITests {
    static func lines(_ s: String) -> [[String: Any]] {
        s.split(whereSeparator: \.isNewline).compactMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
    }

    @Test func listJsonIsNdjsonWithTheRecordedFields() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let r = env.colima("list", "--json")
        #expect(r.code == 0)
        let rows = Self.lines(r.out)
        #expect(rows.count == 2)
        #expect(rows[0]["name"] as? String == "default" && rows[1]["name"] as? String == "work")
        #expect(Set(rows[0].keys) == ["name", "status", "arch", "cpus", "memory", "disk", "runtime", "address"])
        #expect(rows[1]["status"] as? String == "Stopped" && rows[1]["cpus"] as? Int == 2 && rows[1]["memory"] as? Int == 4_294_967_296 && rows[1]["disk"] as? Int == 64_424_509_440)
        #expect(r.out.hasPrefix("{\"name\":\"default\",\"status\":\"Running\",\"arch\":\"aarch64\""))
        let table = env.colima("list")
        #expect(table.out.hasPrefix("PROFILE") && table.out.contains("work") && table.out.contains("4GiB") && table.out.contains("192.168.106.2"))
    }

    @Test func listIsEmptyWithoutMachines() {
        let env = FakeEnv(scenario: "no-colima"); defer { env.cleanup() }
        let r = env.colima("list", "--json")
        #expect(r.code == 0 && r.out.isEmpty)
    }

    @Test func statusJsonFieldsAndStoppedProfileFails() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let r = env.colima("status", "-p", "default", "--json")
        #expect(r.code == 0)
        let j = Self.lines(r.out).first ?? [:]
        #expect(Set(j.keys) == ["display_name", "driver", "arch", "runtime", "mount_type", "docker_socket", "containerd_socket", "kubernetes", "cpu", "memory", "disk", "ip_address"])
        #expect(j["display_name"] as? String == "colima")
        #expect(j["docker_socket"] as? String == "unix://\(env.dir)/colima/default/docker.sock")
        #expect(env.colima("status", "-p", "work", "--json").code == 1)   // busy-20: work is stopped
        #expect(j["driver"] as? String == "macOS Virtualization.Framework" && j["mount_type"] as? String == "virtiofs")
        let stopped = FakeEnv(scenario: "all-stopped"); defer { stopped.cleanup() }
        let s = stopped.colima("status", "-p", "work", "--json")
        #expect(s.code == 1 && s.err.contains("level=fatal msg=\"colima [profile=work] is not running\"") && s.out.isEmpty)
    }

    /// Colima 0.10.3 keeps these fields of an existing machine, warns, and exits 0; a disk cannot shrink (b-rev-1-03).
    @Test func editKeepsFieldsColimaCannotChange() {
        let env = FakeEnv(scenario: "all-stopped"); defer { env.cleanup() }
        let r = env.colima("start", "-p", "work", "--vm-type", "qemu", "--runtime", "containerd", "--arch", "x86_64", "--mount-type", "9p",
                           "--disk", "10", "--activate=false")
        #expect(r.code == 0)
        for flag in ["vm-type", "runtime", "arch", "mount-type"] { #expect(r.err.contains("'\(flag)' cannot be updated after initial setup, discarded")) }
        #expect(r.err.contains("disk size cannot be reduced, ignoring..."))
        let yaml = (try? String(contentsOfFile: env.dir + "/colima/work/colima.yaml", encoding: .utf8)) ?? ""
        #expect(!yaml.contains("qemu") && !yaml.contains("containerd") && !yaml.contains("x86_64"))
    }

    /// The fake takes the flags of Colima 0.10.3 only (`--layer` and `--kubernetes-listen-port` are not Colima's), and `--save-config=false`
    /// keeps the profile's colima.yaml as it was, while the default start writes `autoActivate: false` into it (m3-rev-1-02).
    @Test func rejectsFlagsTheRealToolLacksAndHonoursSaveConfig() {
        let env = FakeEnv(scenario: "all-stopped"); defer { env.cleanup() }
        for flag in ["--layer", "--kubernetes-listen-port=1", "--no-such-flag"] {
            let r = env.colima("start", "-p", "work", flag)
            #expect(r.code == 1 && r.err.contains("unknown flag"))
        }
        let path = env.dir + "/colima/work/colima.yaml"
        let before = (try? String(contentsOfFile: path, encoding: .utf8)) ?? ""
        #expect(env.colima("start", "-p", "work", "--activate=false", "--save-config=false").code == 0)
        #expect((try? String(contentsOfFile: path, encoding: .utf8)) ?? "" == before)
        #expect(env.colima("stop", "-p", "work").code == 0)
        #expect(env.colima("start", "-p", "work", "--activate=false").code == 0)
        #expect(((try? String(contentsOfFile: path, encoding: .utf8)) ?? "").contains("autoActivate: false"))
    }

    /// `--mount none`, `--dns=` and `--env=` clear a list; the real ssh error says `not running`, status says `is not running`;
    /// the usage probe finds the data disk on /var/lib/docker; list --json carries the address (b-rev-1-04, 06, 07, 17).
    @Test func clearedListsSshTextDataDiskAndAddress() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let ssh = env.colima("ssh", "-p", "work", "--", "true")
        #expect(ssh.code == 1 && ssh.err.contains("colima [profile=work] not running") && !ssh.err.contains("is not running"))
        let probe = env.colima("ssh", "-p", "default", "--", "sh", "-c", "df -P -B1 /var/lib/docker 2>/dev/null || df -P -B1 /")
        #expect(probe.code == 0 && probe.out.contains("/var/lib/docker") && !probe.out.contains(" /\n"))
        let rows = Self.lines(env.colima("list", "--json").out)
        #expect(rows[0]["address"] as? String != nil)
        #expect(env.colima("start", "-p", "work", "--mount", "/tmp/a", "--dns", "1.1.1.1", "--activate=false").code == 0)
        #expect(env.colima("stop", "-p", "work").code == 0)
        #expect(env.colima("start", "-p", "work", "--mount", "none", "--dns=", "--env=", "--activate=false").code == 0)
        let yaml = (try? String(contentsOfFile: env.dir + "/colima/work/colima.yaml", encoding: .utf8)) ?? ""
        #expect(!yaml.contains("/tmp/a") && !yaml.contains("1.1.1.1"))
    }

    @Test func startPrintsLogfmtProgressAndLaunchesTheEngine() {
        let env = FakeEnv(scenario: "all-stopped"); defer { env.cleanup() }
        let r = env.colima("start", "-p", "work", "--cpus", "3", "--memory", "4", "--activate=false")
        #expect(r.code == 0)
        let lines = r.err.split(whereSeparator: \.isNewline).map(String.init)
        #expect(lines.allSatisfy { $0.hasPrefix("time=\"") && $0.contains(" level=info msg=") })
        #expect(lines.contains { $0.contains("msg=\"starting ...\" context=docker") })
        #expect(lines.last?.hasSuffix("msg=done") == true)
        let row = Self.lines(env.colima("list", "--json").out).first { $0["name"] as? String == "work" }
        #expect(row?["status"] as? String == "Running" && row?["cpus"] as? Int == 3 && row?["memory"] as? Int == 4 * 1_073_741_824)
        let sock = "\(env.dir)/colima/work/docker.sock"
        #expect(RawClient.request(sock, "GET", "/_ping").text == "OK")
        let info = RawClient.request(sock, "GET", "/info").json as? [String: Any]
        #expect(info?["NCPU"] as? Int == 3)
        #expect(!FileManager.default.fileExists(atPath: env.dir + "/docker/config.json"))
        let again = env.colima("start", "-p", "work")
        #expect(again.code == 0 && again.err.contains("already running"))
        let stop = env.colima("stop", "-p", "work")
        #expect(stop.code == 0)
        #expect(!FileManager.default.fileExists(atPath: sock))
        #expect(env.colima("status", "-p", "work").code == 1)
    }

    @Test func startActivatesTheDockerContextByDefault() throws {
        let env = FakeEnv(scenario: "empty"); defer { env.cleanup() }
        #expect(env.colima("start", "-p", "work").code == 0)
        let cfg = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: env.dir + "/docker/config.json"))) as? [String: Any]
        #expect(cfg?["currentContext"] as? String == "colima-work")
        let created = Self.lines(env.colima("list", "--json").out)
        #expect(created.count == 1 && created[0]["cpus"] as? Int == 2 && created[0]["memory"] as? Int == 2_147_483_648 && created[0]["disk"] as? Int == 107_374_182_400)
    }

    /// Real Colima 0.10.3 (phase M4r): a running machine has its Docker context, a stopped one has none; the seeded world has the running ones, none current.
    @Test func seededMachinesHaveTheirDockerContextsOnlyWhileRunning() throws {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        _ = env.colima("list", "--json")
        func exists(_ name: String) -> Bool {
            let hash = SHA256.hash(data: Data(name.utf8)).map { String(format: "%02x", $0) }.joined()
            return FileManager.default.fileExists(atPath: "\(env.dir)/docker/contexts/meta/\(hash)/meta.json")
        }
        #expect(exists("colima"))
        #expect(!exists("colima-work"))
        #expect(!FileManager.default.fileExists(atPath: env.dir + "/docker/config.json"))
    }

    /// Colima 0.10.3's stop runs `docker context rm --force <ctx>`: the context folder goes and docker forgets it as current (uses `default`,
    /// the owner's report, T7). (Phase M4r read currentContext left naming it; the owner's own Mac showed the reset.)
    @Test func stopRemovesTheContextAndResetsCurrentContext() throws {
        let env = FakeEnv(scenario: "empty"); defer { env.cleanup() }
        #expect(env.colima("start", "-p", "work").code == 0)   // activates: currentContext colima-work
        let hash = SHA256.hash(data: Data("colima-work".utf8)).map { String(format: "%02x", $0) }.joined()
        #expect(FileManager.default.fileExists(atPath: "\(env.dir)/docker/contexts/meta/\(hash)/meta.json"))
        #expect(env.colima("stop", "-p", "work").code == 0)
        #expect(!FileManager.default.fileExists(atPath: "\(env.dir)/docker/contexts/meta/\(hash)/meta.json"))
        let cfg = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: env.dir + "/docker/config.json"))) as? [String: Any]
        #expect(cfg?["currentContext"] == nil)
        #expect(env.colima("start", "-p", "work").code == 0)
        #expect(FileManager.default.fileExists(atPath: "\(env.dir)/docker/contexts/meta/\(hash)/meta.json"))
    }

    @Test func containersSurviveARestartOfTheMachine() throws {
        let env = FakeEnv(scenario: "compose-3"); defer { env.cleanup() }
        _ = env.colima("list", "--json") // brings the engine up
        let sock = "\(env.dir)/colima/default/docker.sock"
        let before = (RawClient.request(sock, "GET", "/containers/json?all=1").json as? [Any])?.count
        #expect(before == 14)
        _ = RawClient.request(sock, "DELETE", "/containers/shop-migrate-1")
        #expect(env.colima("restart").code == 0)
        #expect(RawClient.request(sock, "GET", "/_ping").text == "OK")
        // The engine's objects survive the restart; the machine's stop stopped every container.
        let after = RawClient.request(sock, "GET", "/containers/json?all=1").json as? [[String: Any]] ?? []
        #expect(after.count == 13 && !after.contains { ($0["Names"] as? [String])?.first == "/shop-migrate-1" })
        #expect(after.allSatisfy { $0["State"] as? String == "exited" })
    }

    @Test func deleteNeedsForceAndKeepsDataUnlessAsked() {
        let env = FakeEnv(scenario: "all-stopped"); defer { env.cleanup() }
        let prompt = env.colima("delete", "-p", "work", stdin: "")
        #expect(prompt.code != 0 && prompt.out.contains("[y/N]"))
        #expect(Self.lines(env.colima("list", "--json").out).count == 2)
        #expect(env.colima("delete", "-p", "work", "-f").code == 0)
        #expect(Self.lines(env.colima("list", "--json").out).count == 1)
        #expect(env.colima("delete", "-p", "default", "-f", "--data").code == 0)
        #expect(env.colima("list", "--json").out.isEmpty)
        #expect(env.colima("delete", "-p", "nope", "-f").code == 1)
    }

    @Test func scriptedFailureAndUnknownFlag() {
        let env = FakeEnv(scenario: "empty"); defer { env.cleanup() }
        let r = env.colima("start", "-p", "x", extra: ["FAKE_COLIMA_FAIL": "start:error starting vm: exit status 1"])
        #expect(r.code == 1 && r.err.contains("level=fatal msg=\"error starting vm: exit status 1\""))
        #expect(env.colima("list", "--json").out.isEmpty)
        let bad = env.colima("start", "--bogus")
        #expect(bad.code == 1 && bad.err.contains("unknown flag: --bogus"))
        let list = env.colima("list", extra: ["FAKE_COLIMA_FAIL": "list:boom"])
        #expect(list.code == 1 && list.err.contains("msg=boom"))
    }

    @Test func refusesToRunOutsideAPrivateHome() {
        let none = runProcess(TestPaths.tool("fake-colima"), ["list"], env: [:])
        #expect(none.code != 0 && none.err.contains("COLIMA_HOME is not set"))
        let real = runProcess(TestPaths.tool("fake-colima"), ["list"], env: ["COLIMA_HOME": NSHomeDirectory() + "/.colima"])
        #expect(real.code != 0 && real.err.contains("refuses"))
    }

    @Test func sshRunsTheUsageProbe() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let script = "cat /proc/loadavg; echo @@; nproc; echo @@; cat /proc/meminfo; echo @@; df -P -B1 / /var/lib/docker 2>/dev/null"
        let r = env.colima("ssh", "--profile", "default", "--", "sh", "-c", script)
        #expect(r.code == 0)
        let sections = r.out.components(separatedBy: "@@\n")
        #expect(sections.count == 4)
        #expect(sections[0].split(separator: " ").count >= 3)
        #expect(sections[1] == "4\n")
        #expect(sections[2].contains("MemTotal:       8388608 kB") && sections[2].contains("MemAvailable:"))
        #expect(sections[3].hasPrefix("Filesystem") && sections[3].contains("/var/lib/docker"))
    }

    @Test func versionPrints() {
        let env = FakeEnv(scenario: "empty"); defer { env.cleanup() }
        #expect(env.colima("version").out.hasPrefix("colima version 0.10.3"))
    }

    // MARK: kubectl

    @Test func kubectlListsPodsServicesAndNamespacesAsJson() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let pods = env.kubectl("get", "pods", "-A", "-o", "json")
        let j = (try? JSONSerialization.jsonObject(with: Data(pods.out.utf8))) as? [String: Any]
        #expect(j?["kind"] as? String == "List")
        let items = j?["items"] as? [[String: Any]] ?? []
        #expect(items.count == 10 && items.allSatisfy { $0["kind"] as? String == "Pod" })
        let first = items[0]
        #expect((first["metadata"] as? [String: Any])?["namespace"] as? String == "kube-system")
        #expect((first["status"] as? [String: Any])?["phase"] as? String == "Running")
        let svc = (try? JSONSerialization.jsonObject(with: Data(env.kubectl("get", "services", "-A", "-o", "json").out.utf8))) as? [String: Any]
        #expect((svc?["items"] as? [Any])?.count == 6)
        let ns = (try? JSONSerialization.jsonObject(with: Data(env.kubectl("get", "namespaces", "-o", "json").out.utf8))) as? [String: Any]
        #expect((ns?["items"] as? [Any])?.count == 2)
        let def = (try? JSONSerialization.jsonObject(with: Data(env.kubectl("get", "pods", "-o", "json").out.utf8))) as? [String: Any]
        #expect((def?["items"] as? [Any])?.count == 4)
    }

    @Test func kubectlContextAndFailures() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        #expect(env.kubectl("config", "current-context").out == "colima\n")
        let bad = env.kubectl("--context", "nope", "get", "pods")
        #expect(bad.code == 1 && bad.err.contains("context \"nope\" does not exist"))
        let off = FakeEnv(scenario: "busy-20"); defer { off.cleanup() }
        #expect(off.kubectl("get", "pods").code == 1)
        let broken = FakeEnv(scenario: "error"); defer { broken.cleanup() }
        #expect(broken.kubectl("get", "pods").err.contains("Unable to connect"))
    }

    @Test func kubectlLogsAndDeletePodReplacesIt() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let names = { (env.kubectl("get", "pods", "-n", "default", "-o", "name", "--no-headers").out).split(whereSeparator: \.isNewline).map { String($0.dropFirst(4)) } }
        let before = names()
        let api = before.first { $0.hasPrefix("api-") }!
        let logs = env.kubectl("logs", "-n", "default", api, "--tail", "3")
        #expect(logs.out.split(whereSeparator: \.isNewline).count == 3)
        #expect(env.kubectl("delete", "pod", "-n", "default", api).out == "pod \"\(api)\" deleted\n")
        let after = names()
        #expect(after.count == before.count && !after.contains(api))
        #expect(env.kubectl("delete", "pod", "-n", "default", api).code == 1)
    }

    @Test func kubectlPortForwardPrintsTheLineAndListens() throws {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let p = Process()
        p.executableURL = URL(fileURLWithPath: TestPaths.tool("fake-kubectl"))
        let port = 20000 + Int.random(in: 0..<20000)
        p.arguments = ["port-forward", "-n", "default", "svc/web", "\(port):80"]
        var e = ProcessInfo.processInfo.environment
        for (k, v) in env.env { e[k] = v }
        p.environment = e
        let outPath = env.dir + "/pf.out"
        FileManager.default.createFile(atPath: outPath, contents: nil)
        p.standardOutput = FileHandle(forWritingAtPath: outPath)
        p.standardInput = FileHandle.nullDevice
        try p.run()
        defer { p.terminate() }
        var text = ""
        let deadline = Date().addingTimeInterval(5)
        while !text.contains("Forwarding from 127.0.0.1:\(port) -> 80") && Date() < deadline {
            usleep(50_000)
            text = String(decoding: FileManager.default.contents(atPath: outPath) ?? Data(), as: UTF8.self)
        }
        #expect(text.contains("Forwarding from 127.0.0.1:\(port) -> 80"))
        let (data, _) = try Foundation.URLSession.shared.syncData(URL(string: "http://127.0.0.1:\(port)/")!)
        #expect(String(decoding: data, as: UTF8.self).contains("port-forward to web"))
    }
}

extension URLSession {
    func syncData(_ url: URL) throws -> (Data, URLResponse?) {
        var result: (Data, URLResponse?)?
        var failure: Error?
        let sem = DispatchSemaphore(value: 0)
        dataTask(with: url) { d, r, e in
            if let d { result = (d, r) } else { failure = e }
            sem.signal()
        }.resume()
        sem.wait()
        if let failure { throw failure }
        return result ?? (Data(), nil)
    }
}
