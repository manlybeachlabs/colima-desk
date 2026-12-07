import Darwin
import Foundation

// MARK: list

func cmdList(_ f: Flags) {
    failIfScripted("list")
    // FAKE_COLIMA_LIST_DELAY=<seconds>: the real `colima list` takes a second or more while a machine starts (it asks Lima), so a page that
    // shows Loading for the length of a read flashes on screen. Honoured at every speed: it is a measurement tool, not a pace.
    if let raw = Paths.env["FAKE_COLIMA_LIST_DELAY"], let seconds = Double(raw), seconds > 0 { usleep(UInt32(seconds * 1_000_000)) }
    reconcile()
    let machines = withStateLock { loadState().machines }
    let sorted = machines.sorted { ($0.name == "default" ? "" : $0.name) < ($1.name == "default" ? "" : $1.name) }
    if f.bool("json") == true {
        for m in sorted {
            out(jsonString([("name", m.name), ("status", m.status), ("arch", m.arch), ("cpus", m.cpus),
                            ("memory", m.memory), ("disk", m.disk), ("runtime", m.runtime)]
                            + (m.status == "Running" && m.networkAddress ? [("address", "192.168.106.2")] : [])) + "\n")
        }
        return
    }
    if sorted.isEmpty { info("No instance found"); return }
    let header = ["PROFILE", "STATUS", "ARCH", "CPUS", "MEMORY", "DISK", "RUNTIME", "ADDRESS"]
    var rows = [header]
    for m in sorted {
        rows.append([m.name, m.status, m.arch, String(m.cpus), gib(m.memory), gib(m.disk),
                     m.kubernetes ? m.runtime + "+k3s" : m.runtime, m.status == "Running" && m.networkAddress ? "192.168.106.2" : ""])
    }
    var widths = [Int](repeating: 0, count: header.count)
    for r in rows { for (i, c) in r.enumerated() { widths[i] = max(widths[i], c.count) } }
    for r in rows {
        out(r.enumerated().map { $1.padding(toLength: widths[$0] + 4, withPad: " ", startingAt: 0) }.joined() + "\n")
    }
}

// MARK: status

func cmdStatus(_ f: Flags) {
    failIfScripted("status")
    reconcile()
    let p = profileOf(f)
    guard let m = findMachine(p), m.status == "Running" else { die("\(displayName(p)) is not running") }
    let sock = "unix://" + Paths.socket(p)
    if f.bool("json") == true {
        var pairs: [(String, Any)] = [
            ("display_name", displayName(p)), ("driver", driverName(m)), ("arch", m.arch), ("runtime", m.runtime),
            ("mount_type", m.mountType), ("docker_socket", sock),
            ("containerd_socket", "unix://" + Paths.profileDir(p) + "/containerd.sock"),
        ]
        if m.networkAddress { pairs.append(("ip_address", "192.168.106.2")) }
        pairs += [("kubernetes", m.kubernetes), ("cpu", m.cpus), ("memory", m.memory), ("disk", m.disk)]
        out(jsonString(pairs) + "\n")
        return
    }
    info("\(displayName(p)) is running using \(driverName(m))")
    info("arch: \(m.arch)")
    info("runtime: \(m.runtime)")
    info("mountType: \(m.mountType)")
    if m.networkAddress { info("address: 192.168.106.2") }
    info("socket: \(sock)")
    if m.kubernetes { info("kubernetes: enabled") }
}

// MARK: start / restart

func parseGiB(_ s: String, flag: String) -> Int64 {
    guard let v = Double(s), v > 0 else { die("invalid value for --\(flag): \(s)") }
    return Int64(v * Double(GiB))
}

func normalizeArch(_ a: String) -> String {
    switch a { case "host": return hostArch(); case "arm64", "aarch64": return "aarch64"; case "amd64", "x86_64": return "x86_64"; default: die("unsupported arch: \(a)") }
}

/// Colima 0.10.3 `prepareConfig`: on an existing machine these fields keep their value (a warning, exit 0), and a disk cannot shrink.
func apply(_ f: Flags, to m: inout Machine, creating: Bool) {
    func fixed(_ flag: String) -> Bool {
        if creating || !f.has(flag) { return false }
        logLine("warning", "'\(flag)' cannot be updated after initial setup, discarded")
        return true
    }
    if let v = f.string("cpus") { guard let n = Int(v), n > 0 else { die("invalid value for --cpus: \(v)") }; m.cpus = n }
    if let v = f.string("memory") { m.memory = parseGiB(v, flag: "memory") }
    if let v = f.string("disk") {
        let d = parseGiB(v, flag: "disk")
        if !creating && d < m.disk { logLine("warning", "disk size cannot be reduced, ignoring...") } else { m.disk = d }
    }
    if let v = f.string("root-disk") { m.rootDisk = parseGiB(v, flag: "root-disk") }
    if let v = f.string("vm-type") {
        guard ["qemu", "vz", "krunkit"].contains(v) else { die("invalid vm-type \(v): must be qemu, vz or krunkit") }
        if v == "krunkit", f.bool("vz-rosetta") == true { die("--vz-rosetta is only for the vz VM type") }
        if v == "krunkit", creating, !krunkitOnPath() {
            die("error starting vm: krunkit not found in PATH: install it with 'brew install krunkit'")
        }
        if !fixed("vm-type") {
            m.vmType = v
            if !f.has("mount-type") { m.mountType = v == "qemu" ? "sshfs" : "virtiofs" }
            // Colima 0.10.3 passes 9p to Lima for any engine but vz unless sshfs is asked; Lima's krunkit driver refuses it (real tools, 2026-12-06).
            if v == "krunkit", creating, f.string("mount-type") != "sshfs" {
                die("field `mountType` must be `virtiofs` or `reverse-sshfs` for krunkit driver, got `9p`")
            }
        }
    }
    if let v = f.string("runtime") {
        guard ["docker", "containerd", "incus"].contains(v) else { die("invalid runtime: \(v)") }
        if !fixed("runtime") { m.runtime = v }
    }
    if let v = f.bool("kubernetes") { m.kubernetes = v }
    if let v = f.string("kubernetes-version") { m.kubernetesVersion = v }
    if let v = f.bool("vz-rosetta") { m.vzRosetta = v }
    if f.has("mount") { m.mounts = f.list("mount").filter { $0 != "none" && !$0.isEmpty } }
    if let v = f.string("mount-type") {
        guard ["sshfs", "9p", "virtiofs"].contains(v) else { die("invalid mount type: \(v)") }
        if !fixed("mount-type") { m.mountType = v }
    }
    if let v = f.bool("network-address") {
        if creating || v || !m.networkAddress { m.networkAddress = v }
        else { logLine("warning", "'network-address' cannot be updated after initial setup, discarded") }
    }
    if let v = f.string("arch") { let a = normalizeArch(v); if !fixed("arch") { m.arch = a } }
    if f.has("dns") { m.dns = f.list("dns").filter { !$0.isEmpty } }
    if f.has("env") { m.env = f.list("env").filter { !$0.isEmpty } }
    if let v = f.string("hostname") { m.hostname = v }
    if let v = f.bool("ssh-agent") { m.sshAgent = v }
    if let v = f.string("port-forwarder") {
        guard ["ssh", "grpc", "none"].contains(v) else { die("invalid port forwarder: \(v)") }
        m.portForwarder = v
    }
    if let v = f.string("model-runner") { m.modelRunner = v != "false" }
}

func cmdStart(_ f: Flags, restarting: Bool) {
    let p = profileOf(f)
    let existing = findMachine(p)
    if existing?.status == "Running" {
        info("\(displayName(p)) is already running")
        return
    }
    info("starting \(displayName(p))")
    var m = existing ?? Machine(name: p, status: "Stopped", arch: hostArch(), cpus: 2, memory: 2 * GiB, disk: 100 * GiB)
    let creating = existing == nil
    apply(f, to: &m, creating: creating)
    info("runtime: \(m.runtime)" + (m.kubernetes ? "+k3s" : ""))
    // FAKE_COLIMA_FAIL=start:<message> fails the start. FAKE_COLIMA_FAIL_STEP=download|vm|docker lets the steps before it run first and then fails,
    // leaving what Colima leaves: after `download` a profile folder with its colima.yaml but no machine in `list`; after `vm` or `docker` a machine
    // that `list` shows Stopped (a half-made profile: a retry meets an existing profile). Without a step the start fails at once, as before.
    let failure = scriptedFailure("start")
    let failStep = Paths.env["FAKE_COLIMA_FAIL_STEP"]
    func leaveHalfMade() {
        var half = m
        half.status = "Stopped"
        mutate { st in if !st.machines.contains(where: { $0.name == p }) { st.machines.append(half) } }
        writeColimaYAML(half, autoActivate: f.bool("activate") ?? true)
    }
    if let msg = failure, failStep == nil {
        pause(2, fast: 0.02)
        die(msg)
    }
    // The first create of a profile downloads the Linux image (about 300 MB): a `downloading disk image` line, then a `\r` progress bar that
    // takes FAKE_COLIMA_FIRST_CREATE seconds (default 60) at real speed. Fast speed keeps the old, instant create (no download line).
    let firstCreate = creating && !withStateLock { loadState().retained.contains(p) }
    if creating && firstCreate && speed() > 0 {
        info("downloading disk image ...", context: "vm")
        downloadBar(seconds: Double(Paths.env["FAKE_COLIMA_FIRST_CREATE"] ?? "") ?? 60, failAtPercent: failure != nil && failStep == "download" ? 40 : nil,
                    cacheFile: imageCacheFile(p))
        if let msg = failure, failStep == "download" {
            writeColimaYAML(m, autoActivate: f.bool("activate") ?? true)
            die(msg)
        }
        // Colima unpacks and checks the image before its next line and prints nothing meanwhile (about 20 s on the real tools).
        pause(Double(Paths.env["FAKE_COLIMA_UNPACK"] ?? "") ?? 5)
    } else if let msg = failure, failStep == "download" {
        writeColimaYAML(m, autoActivate: f.bool("activate") ?? true)
        pause(1, fast: 0.02)
        die(msg)
    }
    if creating {
        info("creating and starting ...", context: "vm")
        // The profile is listed (Stopped) from the VM step on, as Colima does: a read of the machines during the create shows it.
        if speed() > 0 { leaveHalfMade() }
        pause(9)
    } else {
        info("starting ...", context: "vm")
        pause(4)
    }
    if let msg = failure, failStep == "vm" {
        leaveHalfMade()
        die(msg)
    }
    info("provisioning ...", context: m.runtime)
    // Colima makes the profile's Docker context while it provisions Docker, with the docker command's own two lines (no `time=`), as
    // media/real/colima-first-start-no-tty.txt shows: the app's "Set up docker commands" step runs from here (EV3-01).
    if creating && m.runtime == "docker" {
        pause(1)
        FileHandle.standardError.write(Data("\(contextName(p))\nSuccessfully created context \"\(contextName(p))\"\n".utf8))
        pause(1)
    } else {
        pause(2)
    }
    if let msg = failure, failStep == "docker" {
        leaveHalfMade()
        die(msg)
    }
    info("starting ...", context: m.runtime)
    pause(1)
    if m.kubernetes {
        // Colima 0.10's k3s lines (environment/container/kubernetes): the first time in a machine it downloads the k3s program and its images
        // into its cache (no amount printed without a terminal), loads the images, then starts k3s and writes the kubeconfig (T3).
        info("provisioning ...", context: "kubernetes")
        pause(1)
        let marker = Paths.profileDir(p) + "/k3s-installed"
        if !FileManager.default.fileExists(atPath: marker) {
            info("downloading and installing ...", context: "kubernetes")
            k3sDownload(seconds: Double(Paths.env["FAKE_COLIMA_K3S_SECONDS"] ?? "") ?? 40)
            info("loading oci images ...", context: "kubernetes")
            pause(6)
            try? FileManager.default.createDirectory(atPath: Paths.profileDir(p), withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: marker, contents: nil)
        }
        info("starting ...", context: "kubernetes")
        pause(4)
        info("updating config ...", context: "kubernetes")
        pause(1)
    }
    m.status = "Running"
    m.stopping = nil
    mutate { s in
        if let i = s.machines.firstIndex(where: { $0.name == p }) { s.machines[i] = m } else { s.machines.append(m) }
        s.retained.removeAll { $0 == p }
    }
    // Colima 0.10.3 `--save-config` (default true) persists the flags, `--activate` included, into the profile's colima.yaml.
    if f.bool("save-config") ?? true { writeColimaYAML(m, autoActivate: f.bool("activate") ?? true) }
    // FAKE_COLIMA_DOCKER_DELAY=<seconds>: the machine lists as Running this long before Docker answers (the real Colima's window between
    // the VM up and dockerd ready; T12's starting state must cover it).
    if let delay = Paths.env["FAKE_COLIMA_DOCKER_DELAY"].flatMap(Double.init), delay > 0 { usleep(useconds_t(delay * 1_000_000)) }
    startDaemon(m)
    writeContext(p, activate: f.bool("activate") ?? true)
    if m.kubernetes { writeKubeconfig(current: (f.bool("activate") ?? true) ? p : nil) }
    info("done")
}

/// The image file the first create grows, like Colima's download into `$HOME/Library/Caches/colima/caches`: only in the private cache
/// `DESK_COLIMA_CACHE_DIR` of Scripts/fake/env.sh (inside /tmp/dk-, or a test's /tmp/dkt-), never a real cache; nil without one.
func imageCacheFile(_ profile: String) -> String? {
    guard let dir = Paths.env["DESK_COLIMA_CACHE_DIR"], dir.hasPrefix("/tmp/dk-") || dir.hasPrefix("/tmp/dkt-"), !dir.contains("..") else { return nil }
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    return dir + "/fake-image-\(profile).tmp"
}

/// k3s as Colima downloads it into its cache: the program (69,009,592 bytes) then the images (170,695,526 bytes), each growing as
/// `<name>.downloading` and renamed when done, sparse, only in the fake's private cache (`imageCacheFile`'s rule). Real speed takes `seconds`.
func k3sDownload(seconds: Double) {
    let files: [(String, UInt64)] = [("fake-k3s-arm64", 69_009_592), ("fake-k3s-airgap-images-arm64.tar.gz", 170_695_526)]
    let total = Double(files.reduce(0) { $0 + $1.1 })
    let dir = imageCacheFile("k3s").map { URL(fileURLWithPath: $0).deletingLastPathComponent().path }
    for (name, size) in files {
        let share = speed() > 0 ? seconds * Double(size) / total : 0.02
        guard let dir else { pause(share, fast: 0.02); continue }
        let partial = dir + "/" + name + ".downloading", done = dir + "/" + name
        try? FileManager.default.removeItem(atPath: done)
        FileManager.default.createFile(atPath: partial, contents: nil)
        let frames = max(2, Int(share * 4))
        if let handle = FileHandle(forWritingAtPath: partial) {
            for i in 1...frames {
                try? handle.truncate(atOffset: size * UInt64(i) / UInt64(frames))
                usleep(UInt32(share / Double(frames) * 1_000_000))
            }
            try? handle.close()
        }
        try? FileManager.default.moveItem(atPath: partial, toPath: done)
    }
}

/// The real image's size (Colima 0.10.3, aarch64): the fake's file grows to it, sparse (no disk used).
let imageBytes: UInt64 = 332_354_401

/// The image download as Lima prints it: carriage-return frames on stderr, no newline until the end ("12.00 MiB / 300.00 MiB [...] 4.00%").
/// With `cacheFile` the file grows with the bar, the way Colima's partial download grows in its cache.
func downloadBar(seconds: Double, failAtPercent: Int? = nil, cacheFile: String? = nil) {
    let total = 300.0, frames = max(2, Int(seconds * 5)), width = 30
    if let cacheFile { FileManager.default.createFile(atPath: cacheFile, contents: nil) }
    let handle = cacheFile.flatMap { FileHandle(forWritingAtPath: $0) }
    defer { try? handle?.close() }
    for i in 1...frames {
        let percent = Double(i) / Double(frames) * 100
        try? handle?.truncate(atOffset: UInt64(Double(imageBytes) * percent / 100))
        if let stop = failAtPercent, percent > Double(stop) {
            FileHandle.standardError.write(Data("\n".utf8))
            return
        }
        // Colima with no terminal (what the app gets) prints no bar at all; FAKE_COLIMA_TTY=1 prints Lima's terminal bar.
        guard Paths.env["FAKE_COLIMA_TTY"] == "1" else {
            usleep(UInt32(seconds / Double(frames) * 1_000_000))
            continue
        }
        let filled = Int(percent / 100 * Double(width))
        let bar = String(repeating: "=", count: max(0, filled - 1)) + (filled > 0 ? ">" : "") + String(repeating: " ", count: width - filled)
        let line = String(format: "\r%.2f MiB / %.2f MiB [%@] %.2f%%", total * percent / 100, total, bar, percent)
        FileHandle.standardError.write(Data(line.utf8))
        usleep(UInt32(seconds / Double(frames) * 1_000_000))
    }
    FileHandle.standardError.write(Data("\n".utf8))
}

func cmdStop(_ f: Flags, quiet: Bool) {
    let p = profileOf(f)
    failIfScripted("stop")
    guard let m = findMachine(p), m.status == "Running" else {
        logLine("warning", "\(displayName(p)) is not running")
        return
    }
    if !quiet { info("stopping \(displayName(p))") }
    // Marked stopping before the daemon goes, under the lock `list` reconciles under: a concurrent `list` never restarts it (m5-flake).
    mutate { s in if let i = s.machines.firstIndex(where: { $0.name == p }) { s.machines[i].stopping = true } }
    info("stopping ...", context: m.runtime)
    pause(1)
    stopDaemon(p)
    // Real Colima 0.10.3 removes the machine's Docker context when it stops (`docker context rm --force`, teardownContext; the next start
    // writes it again); docker forgets it as current and uses `default` (the owner's report, T7).
    removeContext(p)
    info("stopping ...", context: "vm")
    pause(3)
    withStateLock {
        var s = loadState()
        if let i = s.machines.firstIndex(where: { $0.name == p }) { s.machines[i].status = "Stopped"; s.machines[i].stopping = nil }
        saveState(s)
        stopDaemon(p)   // belt and braces: a machine that reads Stopped never keeps a daemon, a pid file or a socket
    }
    info("done")
}

func cmdRestart(_ f: Flags) {
    let p = profileOf(f)
    failIfScripted("restart")
    guard findMachine(p) != nil else { die("colima [profile=\(p)] has not been started before; run start first") }
    info("restarting \(displayName(p))")
    var stopFlags = Flags()
    stopFlags.values["profile"] = [p]
    cmdStop(stopFlags, quiet: true)
    cmdStart(f, restarting: true)
}

// MARK: delete

func cmdDelete(_ f: Flags) {
    let p = profileOf(f)
    failIfScripted("delete")
    guard let m = findMachine(p) else { die("colima [profile=\(p)] does not exist") }
    if f.bool("force") != true {
        out("are you sure you want to delete \(displayName(p)) and all settings? [y/N] ")
        let answer = readLine()?.lowercased() ?? ""
        if answer != "y" && answer != "yes" { die("delete aborted") }
    }
    info("deleting \(displayName(p))")
    if m.status == "Running" {
        info("stopping ...", context: m.runtime)
        stopDaemon(p)
        pause(1)
    }
    info("deleting ...", context: "vm")
    pause(2)
    removeContext(p)
    let keepData = f.bool("data") != true
    mutate { s in
        s.machines.removeAll { $0.name == p }
        if keepData { if !s.retained.contains(p) { s.retained.append(p) } } else { s.retained.removeAll { $0 == p } }
    }
    if m.kubernetes { writeKubeconfig(current: nil) }
    if !keepData { try? FileManager.default.removeItem(atPath: Paths.profileDir(p)) }
    else {
        for name in ["docker.sock", "dockerd.pid"] { unlink(Paths.profileDir(p) + "/" + name) }
    }
    info("done")
}

// MARK: ssh

func cmdSSH(_ f: Flags) {
    failIfScripted("ssh")
    reconcile()
    let p = profileOf(f)
    guard let m = findMachine(p), m.status == "Running" else { die("\(displayName(p)) not running") }
    var cmd = f.afterDashes
    if cmd.isEmpty { cmd = f.positional }
    var shell = VMShell(machine: m)
    if cmd.isEmpty {
        // Interactive: read lines from stdin until exit or EOF.
        while true {
            out("colima:~$ ")
            guard let line = readLine() else { break }
            if let code = shell.run(line) { exit(code) }
        }
        exit(shell.lastExit)
    }
    let line: String
    if let first = cmd.first, ["sh", "bash", "/bin/sh", "/bin/bash"].contains(first), cmd.count >= 3, cmd[1] == "-c" { line = cmd[2] }
    else { line = cmd.joined(separator: " ") }
    let code = shell.run(line)
    exit(code ?? shell.lastExit)
}

/// The canned VM shell behind `colima ssh`: enough for the usage probe.
struct VMShell {
    var machine: Machine
    var lastExit: Int32 = 0

    func tokens(_ s: String) -> [String] {
        var out: [String] = []; var cur = ""; var q: Character?
        for ch in s {
            if let qq = q { if ch == qq { q = nil } else { cur.append(ch) } }
            else if ch == "'" || ch == "\"" { q = ch }
            else if ch == " " { if !cur.isEmpty { out.append(cur); cur = "" } }
            else { cur.append(ch) }
        }
        if !cur.isEmpty { out.append(cur) }
        return out
    }

    /// Returns an exit code when the shell should stop.
    mutating func run(_ script: String) -> Int32? {
        for chain in script.components(separatedBy: ";") {
          // `a || b`: b runs only when a failed.
          for part in chain.components(separatedBy: "||") {
            if part != chain.components(separatedBy: "||").first, lastExit == 0 { break }
            var line = part.trimmingCharacters(in: .whitespaces)
            line = line.replacingOccurrences(of: "2>/dev/null", with: "").trimmingCharacters(in: .whitespaces)
            let t = tokens(line)
            guard let cmd = t.first else { continue }
            let args = Array(t.dropFirst())
            lastExit = 0
            switch cmd {
            case "exit": return Int32(args.first ?? "") ?? lastExit
            case "echo": out(args.joined(separator: " ") + "\n")
            case "nproc": out("\(machine.cpus)\n")
            case "hostname": out((machine.hostname.isEmpty ? "colima" + (machine.name == "default" ? "" : "-" + machine.name) : machine.hostname) + "\n")
            case "whoami": out("user\n")
            case "uname": out(args.contains("-a") ? "Linux colima 6.8.0-51-generic #52-Ubuntu SMP PREEMPT_DYNAMIC aarch64 GNU/Linux\n" : "Linux\n")
            case "cat" where args == ["/proc/uptime"]: out("3600.55 7000.10\n")
            case "cat" where args == ["/proc/loadavg"]: out("0.52 0.41 0.37 2/412 8123\n")
            case "cat" where args == ["/proc/meminfo"]:
                let kb = machine.memory / 1024
                out("""
                MemTotal:       \(kb) kB
                MemFree:        \(kb * 6 / 10) kB
                MemAvailable:   \(kb * 7 / 10) kB
                Buffers:        \(kb / 50) kB
                Cached:         \(kb / 10) kB
                SwapTotal:      0 kB
                SwapFree:       0 kB

                """)
            case "df":
                let total = machine.disk
                let path = args.last { !$0.hasPrefix("-") } ?? "/"
                out("Filesystem     1-blocks      Used Available Capacity Mounted on\n")
                if path.hasPrefix("/var/lib/docker") {
                    out("/dev/vdb1   \(total)  \(total / 5)  \(total * 4 / 5)      20% /var/lib/docker\n")
                } else {
                    out("/dev/vda1   \(machine.rootDisk)  \(machine.rootDisk * 3 / 10)  \(machine.rootDisk * 7 / 10)      30% /\n")
                }
            case "sudo" where args.count >= 2 && args[0] == "k3s" && args[1] == "kubectl":
                // The machine's own kubectl (the Mac has none): fake-kubectl on this machine's context, replacing this process
                // so output and signals reach it directly (a `logs -f` stops when ssh does).
                guard machine.kubernetes else {
                    FileHandle.standardError.write(Data("sudo: k3s: command not found\n".utf8))
                    lastExit = 1
                    continue
                }
                execFakeKubectl(Array(args.dropFirst(2)), context: machine.name == "default" ? "colima" : "colima-" + machine.name)
            default:
                FileHandle.standardError.write(Data("sh: \(cmd): not found\n".utf8))
                lastExit = 127
            }
          }
        }
        return nil
    }
}

/// Replaces this process with fake-kubectl (next to this executable) for `colima ssh -- sudo k3s kubectl ...`.
func execFakeKubectl(_ arguments: [String], context: String) -> Never {
    var folders: [String] = []
    if let here = Bundle.main.executableURL?.resolvingSymlinksInPath().deletingLastPathComponent().path { folders.append(here) }
    folders += (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":").map(String.init)
    guard let path = folders.map({ $0 + "/fake-kubectl" }).first(where: { FileManager.default.isExecutableFile(atPath: $0) }) else {
        FileHandle.standardError.write(Data("sudo: k3s: fake-kubectl not found\n".utf8))
        exit(127)
    }
    let argv = [path, "--context", context] + arguments
    var cArgs: [UnsafeMutablePointer<CChar>?] = argv.map { strdup($0) } + [nil]
    execv(path, &cArgs)
    FileHandle.standardError.write(Data("sudo: could not run kubectl\n".utf8))
    exit(126)
}
