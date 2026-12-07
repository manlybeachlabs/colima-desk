import CryptoKit
import Darwin
import Foundation

let fakeVersion = "0.10.3"

struct Machine: Codable {
    var name: String
    var status: String          // Running | Stopped
    var arch: String
    var cpus: Int
    var memory: Int64           // bytes
    var disk: Int64             // bytes
    var rootDisk: Int64 = 20 * 1_073_741_824
    var runtime: String = "docker"
    var vmType: String = "vz"
    var mountType: String = "virtiofs"
    var kubernetes = false
    var kubernetesVersion = "v1.33.4+k3s1"
    var vzRosetta = false
    var mounts: [String] = []
    var networkAddress = false
    var dns: [String] = []
    var env: [String] = []
    var hostname = ""
    var sshAgent = false
    var portForwarder = "ssh"
    var modelRunner = false
    var engineScenario = "empty"
    var createdAt = Date()
    /// Set while `colima stop` runs: the machine still lists as Running (as the real VM does until it is down), but nothing may bring its
    /// daemon back (real Colima never restarts a stopping machine from `list`). Optional so older state files still decode.
    var stopping: Bool? = nil
}

struct FakeState: Codable {
    var scenario: String
    var machines: [Machine] = []
    /// Profiles deleted without `--data`: their runtime data stays on disk.
    var retained: [String] = []
}

enum Paths {
    static var env: [String: String] { ProcessInfo.processInfo.environment }

    static func realHome() -> String {
        if let pw = getpwuid(getuid()), let dir = pw.pointee.pw_dir { return String(cString: dir) }
        return NSHomeDirectory()
    }

    /// Refuses to run without a private COLIMA_HOME or inside the real ~/.colima.
    static func home() -> String {
        guard let raw = env["COLIMA_HOME"], !raw.isEmpty else {
            die("fake-colima refuses to run: COLIMA_HOME is not set (it must point at a private folder)")
        }
        let std = URL(fileURLWithPath: raw).standardizedFileURL.resolvingSymlinksInPath().path
        let real = URL(fileURLWithPath: realHome() + "/.colima").standardizedFileURL.resolvingSymlinksInPath().path
        if std == real || std.hasPrefix(real + "/") {
            die("fake-colima refuses to run: COLIMA_HOME is the real ~/.colima")
        }
        return std
    }

    static var statePath: String { home() + "/fake-state.json" }
    static func profileDir(_ p: String) -> String { home() + "/" + p }
    static func socket(_ p: String) -> String { profileDir(p) + "/docker.sock" }
    static func pidFile(_ p: String) -> String { profileDir(p) + "/dockerd.pid" }
    /// Lima's home: LIMA_HOME, else `<COLIMA_HOME>/_lima` (private like COLIMA_HOME; never the real ~/.lima).
    static func limaHome() -> String {
        if let raw = env["LIMA_HOME"], !raw.isEmpty {
            let std = URL(fileURLWithPath: raw).standardizedFileURL.resolvingSymlinksInPath().path
            let real = URL(fileURLWithPath: realHome() + "/.lima").standardizedFileURL.resolvingSymlinksInPath().path
            if std == real || std.hasPrefix(real + "/") { die("fake-colima refuses to run: LIMA_HOME is the real ~/.lima") }
            return std
        }
        return home() + "/_lima"
    }
    /// The host agent's pid file Colima Desk reads for the machine Stats tab (`<LIMA_HOME>/colima[-<profile>]/ha.pid`).
    static func hostAgentPidFile(_ p: String) -> String { limaHome() + "/" + (p == "default" ? "colima" : "colima-\(p)") + "/ha.pid" }
}

// MARK: Logging (logrus text format on stderr)

func logQuote(_ s: String) -> String {
    let plain = !s.isEmpty && s.allSatisfy { $0.isLetter || $0.isNumber || "-._/@^+".contains($0) }
    if plain { return s }
    let escaped = s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
    return "\"\(escaped)\""
}

func timestamp() -> String {
    let f = ISO8601DateFormatter()
    f.timeZone = TimeZone.current
    f.formatOptions = [.withInternetDateTime]
    return f.string(from: Date())
}

func logLine(_ level: String, _ msg: String, context: String? = nil) {
    var line = "time=\"\(timestamp())\" level=\(level) msg=\(logQuote(msg))"
    if let context { line += " context=\(context)" }
    FileHandle.standardError.write(Data((line + "\n").utf8))
}

func info(_ msg: String, context: String? = nil) { logLine("info", msg, context: context) }

func die(_ msg: String, code: Int32 = 1) -> Never {
    logLine("fatal", msg)
    exit(code)
}

func out(_ s: String) { FileHandle.standardOutput.write(Data(s.utf8)) }

// MARK: State file with an inter-process lock

func withStateLock<T>(_ body: () -> T) -> T {
    let home = Paths.home()
    try? FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
    let fd = open(home + "/fake-state.lock", O_CREAT | O_RDWR, 0o600)
    if fd >= 0 { flock(fd, LOCK_EX) }
    defer { if fd >= 0 { flock(fd, LOCK_UN); close(fd) } }
    return body()
}

func loadState() -> FakeState {
    if let data = FileManager.default.contents(atPath: Paths.statePath),
       let s = try? JSONDecoder.iso.decode(FakeState.self, from: data) { return s }
    return seedState()
}

func saveState(_ s: FakeState) {
    let enc = JSONEncoder()
    enc.dateEncodingStrategy = .iso8601
    enc.outputFormatting = [.prettyPrinted, .sortedKeys]
    guard let data = try? enc.encode(s) else { return }
    let tmp = Paths.statePath + ".tmp"
    FileManager.default.createFile(atPath: tmp, contents: data)
    rename(tmp, Paths.statePath)
}

func mutate(_ body: (inout FakeState) -> Void) {
    withStateLock {
        var s = loadState()
        body(&s)
        saveState(s)
    }
}

extension JSONDecoder {
    static var iso: JSONDecoder { let d = JSONDecoder(); d.dateDecodingStrategy = .iso8601; return d }
}

let GiB: Int64 = 1_073_741_824

func seedState() -> FakeState {
    let scenario = Paths.env["FAKE_COLIMA_SCENARIO"] ?? Paths.env["FAKE_DOCKER_SCENARIO"] ?? "empty"
    var s = FakeState(scenario: scenario)
    func machine(_ name: String, cpus: Int, mem: Int64, disk: Int64, status: String, scenario: String, k8s: Bool = false) -> Machine {
        var m = Machine(name: name, status: status, arch: hostArch(), cpus: cpus, memory: mem * GiB, disk: disk * GiB)
        // FAKE_COLIMA_ENGINE_SCENARIO: the engine of the machines that run on another scenario than Colima itself (busy-20 machines over an `error` engine).
        m.engineScenario = scenario == "empty" ? scenario : (Paths.env["FAKE_COLIMA_ENGINE_SCENARIO"] ?? scenario)
        m.kubernetes = k8s
        return m
    }
    // The machines of DeskFakes (`World.seed`): busy-20 is `default` (running, 4 CPUs, 8 GiB, 100 GiB, an address) and `work` (stopped, 2, 4, 60);
    // all-stopped and error have both, compose-3 and k8s-on only `default`. `work` keeps an empty engine.
    func busy(_ status: String, scenario: String) -> [Machine] {
        var main = machine("default", cpus: 4, mem: 8, disk: 100, status: status, scenario: scenario)
        main.networkAddress = true
        return [main, machine("work", cpus: 2, mem: 4, disk: 60, status: "Stopped", scenario: "empty")]
    }
    switch scenario {
    case "busy-20", "error":
        s.machines = busy("Running", scenario: scenario)
    case "all-stopped":
        s.machines = busy("Stopped", scenario: scenario)
    case "busy-200":
        var main = machine("default", cpus: 4, mem: 8, disk: 100, status: "Running", scenario: scenario)
        main.networkAddress = true
        s.machines = [main]
    case "two-running":
        // default runs the busy-20 engine, work its own five containers (engine scenario two-running); contexts colima and colima-work.
        var main = machine("default", cpus: 4, mem: 8, disk: 100, status: "Running", scenario: "busy-20")
        main.networkAddress = true
        s.machines = [main, machine("work", cpus: 2, mem: 4, disk: 60, status: "Running", scenario: "two-running")]
    case "compose-3":
        s.machines = [machine("default", cpus: 4, mem: 8, disk: 100, status: "Running", scenario: scenario)]
    case "k8s-on":
        s.machines = [machine("default", cpus: 4, mem: 8, disk: 100, status: "Running", scenario: scenario, k8s: true)]
    default: // empty, no-colima
        break
    }
    for m in s.machines { writeColimaYAML(m) }
    return s
}

func hostArch() -> String {
    var u = utsname()
    uname(&u)
    let m = withUnsafeBytes(of: &u.machine) { String(cString: $0.bindMemory(to: CChar.self).baseAddress!) }
    return m == "arm64" ? "aarch64" : m
}

// MARK: Formatting helpers

func gib(_ bytes: Int64) -> String {
    let v = Double(bytes) / Double(GiB)
    return v == v.rounded() ? "\(Int(v))GiB" : String(format: "%.1fGiB", v)
}

func driverName(_ m: Machine) -> String {
    switch m.vmType {
    case "qemu": return "QEMU"
    case "krunkit": return "krunkit"
    default: return "macOS Virtualization.Framework"
    }
}

func displayName(_ p: String) -> String { p == "default" ? "colima" : "colima [profile=\(p)]" }
func contextName(_ p: String) -> String { p == "default" ? "colima" : "colima-\(p)" }

func jsonString(_ obj: [(String, Any)]) -> String {
    // Keeps the key order of the real output (Go struct order).
    var parts: [String] = []
    for (k, v) in obj {
        let data = (try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed, .withoutEscapingSlashes])) ?? Data("null".utf8)
        parts.append("\"\(k)\":" + String(decoding: data, as: UTF8.self))
    }
    return "{" + parts.joined(separator: ",") + "}"
}

// MARK: Fake daemon control

func dockerdBinary() -> String? {
    if let p = Paths.env["FAKE_DOCKERD_PATH"], FileManager.default.isExecutableFile(atPath: p) { return p }
    let exe = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])
    let sibling = exe.resolvingSymlinksInPath().deletingLastPathComponent().appendingPathComponent("fake-dockerd").path
    if FileManager.default.isExecutableFile(atPath: sibling) { return sibling }
    for dir in (Paths.env["PATH"] ?? "").split(separator: ":") {
        let p = "\(dir)/fake-dockerd"
        if FileManager.default.isExecutableFile(atPath: p) { return p }
    }
    return nil
}

func readPid(_ profile: String) -> Int32? {
    guard let t = try? String(contentsOfFile: Paths.pidFile(profile), encoding: .utf8) else { return nil }
    return Int32(t.trimmingCharacters(in: .whitespacesAndNewlines))
}

func daemonAlive(_ profile: String) -> Bool {
    guard let pid = readPid(profile), kill(pid, 0) == 0 else { return false }
    return FileManager.default.fileExists(atPath: Paths.socket(profile))
}

/// The fake has no Lima host agent: fake-dockerd (a harmless process of the fake machine, alive while it runs) stands in, so the Stats tab has a
/// real process to read.
func writeHostAgentPid(_ profile: String, _ pid: Int32) {
    let file = Paths.hostAgentPidFile(profile)
    try? FileManager.default.createDirectory(atPath: (file as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
    FileManager.default.createFile(atPath: file, contents: Data("\(pid)\n".utf8))
}

func startDaemon(_ m: Machine) {
    if daemonAlive(m.name) {
        if let pid = readPid(m.name), !FileManager.default.fileExists(atPath: Paths.hostAgentPidFile(m.name)) { writeHostAgentPid(m.name, pid) }
        return
    }
    guard let bin = dockerdBinary() else { die("fake-dockerd not found next to fake-colima (set FAKE_DOCKERD_PATH)") }
    let dir = Paths.profileDir(m.name)
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    unlink(Paths.socket(m.name))
    let logPath = dir + "/dockerd.log"
    let args = [bin, "--socket", Paths.socket(m.name), "--scenario", m.engineScenario, "--profile", m.name,
                "--cpus", String(m.cpus), "--memory", String(m.memory), "--state", dir + "/engine-state.json"]
    guard let pid = spawnDetached(args, log: logPath) else { die("could not start fake-dockerd") }
    FileManager.default.createFile(atPath: Paths.pidFile(m.name), contents: Data("\(pid)\n".utf8))
    writeHostAgentPid(m.name, pid)
    for _ in 0..<100 {
        if FileManager.default.fileExists(atPath: Paths.socket(m.name)) { return }
        usleep(50_000)
    }
    die("fake docker daemon did not come up (see \(dir)/dockerd.log)")
}

func stopDaemon(_ profile: String) {
    if let pid = readPid(profile) {
        kill(pid, SIGTERM)
        for _ in 0..<60 { if kill(pid, 0) != 0 { break }; usleep(50_000) }
    }
    unlink(Paths.pidFile(profile))
    unlink(Paths.hostAgentPidFile(profile))
    unlink(Paths.socket(profile))
}

/// Machines marked Running get their daemon back if it is gone (the env was restarted). The check and the start hold the state lock, so a
/// `colima stop` (which marks the machine stopping under the same lock before it kills the daemon) can never be undone halfway.
func reconcile() {
    let s = withStateLock { () -> FakeState in
        let s = loadState()
        for m in s.machines where m.status == "Running" && m.stopping != true && !daemonAlive(m.name) { startDaemon(m) }
        // Real Colima writes the machine's Docker context when it starts and removes it when it stops (phase M4r, Colima 0.10.3): a seeded
        // RUNNING machine has its context (never made current: Docker stays on `default` until a start or a switch), a stopped one has none.
        if let cfg = dockerConfigDir() {
            for m in s.machines where m.status == "Running" && m.stopping != true
                && !FileManager.default.fileExists(atPath: contextDir(cfg, contextName(m.name)) + "/meta.json") {
                writeContext(m.name, activate: false)
            }
        }
        return s
    }
    if s.machines.contains(where: \.kubernetes), let k = kubeconfigPath(), !FileManager.default.fileExists(atPath: k) { writeKubeconfig(current: nil) }
    reconcileDockerDesktop()
}

// MARK: Docker Desktop stand-in (Migrate from Docker Desktop, D-042)

/// FAKE_DOCKER_DESKTOP=1: a second fake dockerd (scenario docker-desktop) stands for Docker Desktop, with its `desktop-linux` context in the
/// private DOCKER_CONFIG; =stopped: the context only (Docker Desktop installed, not running). FAKE_DOCKER_DESKTOP_FAIL=<name>: that image,
/// volume or container cannot be read from it. The real Docker Desktop is never used.
func reconcileDockerDesktop() {
    guard let mode = Paths.env["FAKE_DOCKER_DESKTOP"], !mode.isEmpty, mode != "0", let cfg = dockerConfigDir() else { return }
    let dir = (cfg as NSString).deletingLastPathComponent + "/desktop"
    let socket = dir + "/docker.sock"
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    let contextFolder = contextDir(cfg, "desktop-linux")
    if !FileManager.default.fileExists(atPath: contextFolder + "/meta.json") {
        try? FileManager.default.createDirectory(atPath: contextFolder, withIntermediateDirectories: true)
        let meta: [String: Any] = ["Name": "desktop-linux", "Metadata": ["Description": "Docker Desktop"],
                                   "Endpoints": ["docker": ["Host": "unix://" + socket, "SkipTLSVerify": false]]]
        if let d = try? JSONSerialization.data(withJSONObject: meta, options: [.sortedKeys, .withoutEscapingSlashes]) {
            FileManager.default.createFile(atPath: contextFolder + "/meta.json", contents: d)
        }
    }
    guard mode != "stopped" else { return }
    let pidFile = dir + "/dockerd.pid"
    if let text = try? String(contentsOfFile: pidFile, encoding: .utf8), let pid = Int32(text.trimmingCharacters(in: .whitespacesAndNewlines)),
       kill(pid, 0) == 0, FileManager.default.fileExists(atPath: socket) { return }
    guard let bin = dockerdBinary() else { return }
    unlink(socket)
    var args = [bin, "--socket", socket, "--scenario", "docker-desktop", "--profile", "docker-desktop"]
    if let fail = Paths.env["FAKE_DOCKER_DESKTOP_FAIL"], !fail.isEmpty { args += ["--fail", fail] }
    guard let pid = spawnDetached(args, log: dir + "/dockerd.log") else { return }
    FileManager.default.createFile(atPath: pidFile, contents: Data("\(pid)\n".utf8))
    for _ in 0..<100 {
        if FileManager.default.fileExists(atPath: socket) { return }
        usleep(50_000)
    }
}

// MARK: Docker contexts (private DOCKER_CONFIG only)

func dockerConfigDir() -> String? {
    guard let d = Paths.env["DOCKER_CONFIG"], !d.isEmpty else { return nil }
    let std = URL(fileURLWithPath: d).standardizedFileURL.resolvingSymlinksInPath().path
    let real = URL(fileURLWithPath: Paths.realHome() + "/.docker").standardizedFileURL.resolvingSymlinksInPath().path
    if std == real || std.hasPrefix(real + "/") { return nil }
    return std
}

func contextDir(_ cfg: String, _ name: String) -> String {
    let hash = SHA256.hash(data: Data(name.utf8)).map { String(format: "%02x", $0) }.joined()
    return "\(cfg)/contexts/meta/\(hash)"
}

func writeContext(_ profile: String, activate: Bool) {
    guard let cfg = dockerConfigDir() else {
        logLine("warning", "DOCKER_CONFIG is not a private folder; Docker context left alone")
        return
    }
    let name = contextName(profile)
    let dir = contextDir(cfg, name)
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    let meta: [String: Any] = ["Name": name, "Metadata": ["Description": "colima"],
                               "Endpoints": ["docker": ["Host": "unix://" + Paths.socket(profile), "SkipTLSVerify": false]]]
    if let d = try? JSONSerialization.data(withJSONObject: meta, options: [.sortedKeys, .withoutEscapingSlashes]) {
        FileManager.default.createFile(atPath: dir + "/meta.json", contents: d)
    }
    if activate {
        let path = cfg + "/config.json"
        var obj = (FileManager.default.contents(atPath: path).flatMap { try? JSONSerialization.jsonObject(with: $0) }) as? [String: Any] ?? [:]
        obj["currentContext"] = name
        if let d = try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
            FileManager.default.createFile(atPath: path, contents: d)
        }
    }
}

/// The context's folder goes, and `currentContext` when it named this context (docker's `context rm --force`).
func removeContext(_ profile: String) {
    guard let cfg = dockerConfigDir() else { return }
    try? FileManager.default.removeItem(atPath: contextDir(cfg, contextName(profile)))
    // Colima 0.10.3 runs `docker context rm --force <name>`: removing the current context makes docker forget it (currentContext goes,
    // docker uses `default`, /var/run/docker.sock: the owner's report, T7).
    let path = cfg + "/config.json"
    guard var obj = (FileManager.default.contents(atPath: path).flatMap { try? JSONSerialization.jsonObject(with: $0) }) as? [String: Any],
          obj["currentContext"] as? String == contextName(profile) else { return }
    obj.removeValue(forKey: "currentContext")
    if let d = try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
        FileManager.default.createFile(atPath: path, contents: d)
    }
}

// MARK: kubeconfig (private KUBECONFIG only)

func kubeconfigPath() -> String? {
    guard let k = Paths.env["KUBECONFIG"], !k.isEmpty else { return nil }
    let first = String(k.split(separator: ":").first ?? "")
    let std = URL(fileURLWithPath: first).standardizedFileURL.resolvingSymlinksInPath().path
    let real = URL(fileURLWithPath: Paths.realHome() + "/.kube").standardizedFileURL.resolvingSymlinksInPath().path
    if std == real || std.hasPrefix(real + "/") { return nil }
    return std
}

/// Rewrites the private kubeconfig with one context per Kubernetes machine.
func writeKubeconfig(current: String?) {
    guard let path = kubeconfigPath() else { return }
    let s = withStateLock { loadState() }
    let ks = s.machines.filter(\.kubernetes)
    var previous: String?
    if let text = try? String(contentsOfFile: path, encoding: .utf8) {
        for line in text.components(separatedBy: "\n") where line.hasPrefix("current-context:") {
            previous = line.dropFirst(16).trimmingCharacters(in: .whitespaces)
        }
    }
    var y = "apiVersion: v1\nkind: Config\npreferences: {}\nclusters:\n"
    for m in ks { y += "- cluster:\n    server: https://127.0.0.1:6443\n    insecure-skip-tls-verify: true\n  name: \(contextName(m.name))\n" }
    y += "contexts:\n"
    for m in ks { y += "- context:\n    cluster: \(contextName(m.name))\n    user: \(contextName(m.name))\n  name: \(contextName(m.name))\n" }
    y += "users:\n"
    for m in ks { y += "- name: \(contextName(m.name))\n  user:\n    token: fake\n" }
    let cur = current.map(contextName) ?? previous.flatMap { p in ks.contains { contextName($0.name) == p } ? p : nil } ?? ks.first.map { contextName($0.name) }
    if let cur { y += "current-context: \(cur)\n" }
    try? FileManager.default.createDirectory(atPath: URL(fileURLWithPath: path).deletingLastPathComponent().path, withIntermediateDirectories: true)
    FileManager.default.createFile(atPath: path, contents: Data(y.utf8))
}


/// Starts a daemon in its own session with stdin on /dev/null, stdout and stderr in `log`,
/// and no other inherited file descriptor (a daemon must never hold a caller's pipe open).
func spawnDetached(_ args: [String], log: String) -> pid_t? {
    var attr: posix_spawnattr_t?
    posix_spawnattr_init(&attr)
    posix_spawnattr_setflags(&attr, Int16(0x0400 | POSIX_SPAWN_CLOEXEC_DEFAULT)) // POSIX_SPAWN_SETSID
    var actions: posix_spawn_file_actions_t?
    posix_spawn_file_actions_init(&actions)
    posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0)
    posix_spawn_file_actions_addopen(&actions, 1, log, O_WRONLY | O_CREAT | O_TRUNC, 0o644)
    posix_spawn_file_actions_adddup2(&actions, 1, 2)
    defer { posix_spawnattr_destroy(&attr); posix_spawn_file_actions_destroy(&actions) }
    var cArgs: [UnsafeMutablePointer<CChar>?] = args.map { strdup($0) } + [nil]
    var cEnv: [UnsafeMutablePointer<CChar>?] = ProcessInfo.processInfo.environment.map { strdup("\($0.key)=\($0.value)") } + [nil]
    defer { for p in cArgs { free(p) }; for p in cEnv { free(p) } }
    var pid: pid_t = 0
    let rc = posix_spawn(&pid, args[0], &actions, &attr, &cArgs, &cEnv)
    return rc == 0 ? pid : nil
}

/// Closes every inherited descriptor above stderr (a test harness may leak its pipes into us).
func closeInheritedDescriptors() {
    for fd in 3..<1024 { close(Int32(fd)) }
}

/// The scenario this COLIMA_HOME was seeded with.
func loadScenario() -> String { withStateLock { loadState().scenario } }

// MARK: colima.yaml (what the real Colima writes on every start)

/// Writes `$COLIMA_HOME/<profile>/colima.yaml` with the subset of Colima 0.10's template the app reads (DeskEngine `ColimaConfigFile`).
func writeColimaYAML(_ m: Machine, autoActivate: Bool = true) {
    func num(_ bytes: Int64) -> String {
        let v = Double(bytes) / Double(GiB)
        return v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v)
    }
    func list(_ items: [String], indent: String) -> String { items.isEmpty ? " []" : "\n" + items.map { "\(indent)- \($0)" }.joined(separator: "\n") }
    var envBlock = " {}"
    if !m.env.isEmpty {
        envBlock = "\n" + m.env.map { pair -> String in
            let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
            return "  \(parts[0]): \"\(parts.count > 1 ? parts[1] : "")\""
        }.joined(separator: "\n")
    }
    let mounts = m.mounts.isEmpty ? " []" : "\n" + m.mounts.map { spec -> String in
        let writable = spec.hasSuffix(":w")
        let location = writable ? String(spec.dropLast(2)) : spec
        return "  - location: \(location)\n    writable: \(writable)"
    }.joined(separator: "\n")
    let yaml = """
    # Written by fake-colima (the subset of Colima's colima.yaml the app reads).
    cpu: \(m.cpus)
    disk: \(num(m.disk))
    memory: \(num(m.memory))
    arch: \(m.arch)
    runtime: \(m.runtime)
    hostname: "\(m.hostname)"
    kubernetes:
      enabled: \(m.kubernetes)
      version: \(m.kubernetesVersion)
    autoActivate: \(autoActivate)
    network:
      address: \(m.networkAddress)
      dns:\(list(m.dns, indent: "    "))
    forwardAgent: \(m.sshAgent)
    vmType: \(m.vmType)
    portForwarder: \(m.portForwarder)
    rosetta: \(m.vzRosetta)
    mountType: \(m.mountType)
    mounts:\(mounts)
    env:\(envBlock)
    rootDisk: \(num(m.rootDisk))

    """
    let dir = Paths.profileDir(m.name)
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    FileManager.default.createFile(atPath: dir + "/colima.yaml", contents: Data(yaml.utf8))
}
