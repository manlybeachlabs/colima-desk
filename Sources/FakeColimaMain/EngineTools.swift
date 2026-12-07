import Darwin
import Foundation

// fake-colima answers as `limactl`, `krunkit` and `brew` too when linked under those names (Scripts/fake/env.sh), so the engine
// capability (D-039) and Install Krunkit run on the fakes. Knobs:
//   FAKE_LIMA_KRUNKIT=0       `limactl info` lists no krunkit driver
//   FAKE_KRUNKIT=ok|missing   missing: the linked `krunkit` fails `--version` (as not installed) until the fake brew installs it
//   FAKE_BREW_FAIL=1|<formula> the fake `brew install` fails after its first lines (1: every formula; a name: only that one)
//   FAKE_BREW_SPEED=real      about a second per output line (a few seconds per formula); default: FAKE_COLIMA_SPEED's pace
// The fake `brew install <formula>...` installs `colima` (a `colima` link to this program), `docker` (a `docker` link) and `krunkit`
// into the fake bin folder; FAKE_BREW=missing (on the app) hides brew (the app's tool check; env.sh then links none).

/// The folder the fake tools live in (fake-colima's link folder: `<fake dir>/bin`).
func fakeBinFolder() -> String {
    let invoked = CommandLine.arguments[0]
    if invoked.contains("/") { return (invoked as NSString).deletingLastPathComponent }
    for dir in (Paths.env["PATH"] ?? "").split(separator: ":") where FileManager.default.isExecutableFile(atPath: "\(dir)/\(invoked)") {
        return String(dir)
    }
    return FileManager.default.currentDirectoryPath
}

func runEngineTool(_ name: String, _ args: [String]) -> Never {
    switch name {
    case "limactl":
        guard args.first == "info" else { die("fake limactl: only `limactl info` is answered") }
        let types = Paths.env["FAKE_LIMA_KRUNKIT"] == "0" ? ["qemu", "vz"] : ["krunkit", "qemu", "vz"]
        out("{\"version\":\"2.3.0\",\"vmTypes\":[\(types.map { "\"\($0)\"" }.joined(separator: ","))],\"defaultTemplate\":{}}\n")
        exit(0)
    case "krunkit":
        guard fakeKrunkitInstalled() else { die("krunkit: not installed (fake, FAKE_KRUNKIT=missing)", code: 127) }
        if args.contains("--version") || args.contains("-V") { out("krunkit 1.3.2\n"); exit(0) }
        die("fake krunkit: only --version is answered")
    case "docker":
        // The fake docker command (D-040): only `docker --version` (the tools check); it exists only where env.sh or the fake brew linked it.
        if args.first == "--version" || args.first == "-v" { out("Docker version 28.5.1, build fake\n"); exit(0) }
        fakeDockerContextCommand(args)
        die("fake docker: only `docker --version`, `docker context show` and `docker ps` / `docker info` / `docker compose ls` are answered")
    case "brew":
        runFakeBrew(args)
    default:
        die("fake tool \(name) is not known")
    }
}

let krunkitMarker = ".krunkit-installed"

/// The fake krunkit answers: FAKE_KRUNKIT is not `missing`, or the fake brew installed it.
func fakeKrunkitInstalled() -> Bool {
    Paths.env["FAKE_KRUNKIT"] != "missing" || FileManager.default.fileExists(atPath: fakeBinFolder() + "/" + krunkitMarker)
}

/// Real Colima fails a krunkit start when the krunkit program is missing.
func krunkitOnPath() -> Bool {
    for dir in (Paths.env["PATH"] ?? "").split(separator: ":") where FileManager.default.isExecutableFile(atPath: "\(dir)/krunkit") {
        if Paths.env["FAKE_KRUNKIT"] != "missing" || FileManager.default.fileExists(atPath: "\(dir)/" + krunkitMarker) { return true }
    }
    return false
}

/// The lines of the fake `brew install <formula>` (Homebrew 4's shape; the same as DeskKit's `ToolWords.sampleBrewLines`).
func fakeBrewLines(_ formula: String) -> [String] {
    switch formula {
    case "krunkit": ["==> Tapping slp/krunkit", "==> Fetching downloads for: krunkit",
                     "==> Fetching dependencies for slp/krunkit/krunkit: libkrun-efi, virglrenderer",
                     "==> Pouring libkrun-efi--1.19.4.arm64_sequoia.bottle.tar.gz",
                     "==> Pouring krunkit--1.3.2.arm64_sequoia.bottle.tar.gz",
                     "🍺  /opt/homebrew/Cellar/krunkit/1.3.2: 9 files, 1.4MB"]
    case "colima": ["==> Fetching downloads for: colima", "==> Fetching dependencies for colima: lima",
                    "==> Pouring lima--2.0.1.arm64_tahoe.bottle.tar.gz", "==> Pouring colima--0.10.3.arm64_tahoe.bottle.tar.gz",
                    "🍺  /opt/homebrew/Cellar/colima/0.10.3: 11 files, 31.2MB"]
    case "docker": ["==> Fetching downloads for: docker", "==> Fetching dependencies for docker: docker-completion",
                    "==> Pouring docker-completion--28.5.1.all.bottle.tar.gz", "==> Pouring docker--28.5.1.arm64_tahoe.bottle.tar.gz",
                    "🍺  /opt/homebrew/Cellar/docker/28.5.1: 13 files, 39.8MB"]
    default: []
    }
}

func runFakeBrew(_ args: [String]) -> Never {
    let formulas = Array(args.dropFirst()).filter { !$0.hasPrefix("-") }
    guard args.first == "install", !formulas.isEmpty else { die("fake brew: only `brew install <formula>...` is answered") }
    let known = ["colima", "docker", "krunkit"]
    if let unknown = formulas.first(where: { !known.contains($0) }) {
        die("Error: No available formula with the name \"\(unknown)\". (fake brew knows colima, docker, krunkit)")
    }
    let real = Paths.env["FAKE_BREW_SPEED"] == "real"
    let fail = Paths.env["FAKE_BREW_FAIL"] ?? ""
    let folder = fakeBinFolder()
    let me = URL(fileURLWithPath: CommandLine.arguments[0].contains("/") ? CommandLine.arguments[0] : folder + "/brew").resolvingSymlinksInPath().path
    for formula in formulas {
        let lines = fakeBrewLines(formula)
        for (i, line) in lines.dropLast().enumerated() {
            out(line + "\n")
            if real { usleep(900_000) } else { pause(0.6, fast: 0.15) }
            if i == 1, fail == "1" || fail.split(separator: ",").contains(Substring(formula)) {
                FileHandle.standardError.write(Data("Error: \(formula): Failed to download resource (fake)\n".utf8))
                exit(1)
            }
        }
        // The fake tool appears next to the fake tools (a link to this program) and answers from now on.
        let target = folder + "/" + formula
        if formula != "krunkit" || !FileManager.default.isExecutableFile(atPath: target) {
            try? FileManager.default.removeItem(atPath: target)
            do { try FileManager.default.createSymbolicLink(atPath: target, withDestinationPath: me) } catch { die("fake brew: \(error.localizedDescription)") }
        }
        if formula == "krunkit" { FileManager.default.createFile(atPath: folder + "/" + krunkitMarker, contents: Data()) }
        out((lines.last ?? "") + "\n")
    }
    exit(0)
}

/// T7: where `docker` goes, read from the private DOCKER_CONFIG as the docker CLI reads it. `docker context show` prints the current
/// context; `docker ps` (and `info`, `compose ls`) on a Colima context connects to its socket and fails as docker does when nothing listens;
/// on any other context (the seeded `orbstack`, docker's `default`) it says that engine answered: never a real socket, never a real engine.
func fakeDockerContextCommand(_ args: [String]) {
    guard let cfg = dockerConfigDir() else { return }
    let config = (FileManager.default.contents(atPath: cfg + "/config.json").flatMap { try? JSONSerialization.jsonObject(with: $0) }) as? [String: Any]
    let named = (Paths.env["DOCKER_CONTEXT"]).flatMap { $0.isEmpty ? nil : $0 } ?? (config?["currentContext"] as? String) ?? "default"
    if args.starts(with: ["context", "show"]) { out(named + "\n"); exit(0) }
    guard ["ps", "info"].contains(args.first ?? "") || args.starts(with: ["compose", "ls"]) else { return }
    if named != "default" && !FileManager.default.fileExists(atPath: contextDir(cfg, named) + "/meta.json") {
        die("context \"\(named)\" does not exist")
    }
    guard named == "colima" || named.hasPrefix("colima-") else { out("fake docker: \(named) answered (not Colima)\n"); exit(0) }
    let meta = (FileManager.default.contents(atPath: contextDir(cfg, named) + "/meta.json").flatMap { try? JSONSerialization.jsonObject(with: $0) }) as? [String: Any]
    let host = ((meta?["Endpoints"] as? [String: Any])?["docker"] as? [String: Any])?["Host"] as? String ?? ""
    let path = host.hasPrefix("unix://") ? String(host.dropFirst("unix://".count)) : host
    guard path.hasPrefix("/tmp/dk-"), unixSocketAnswers(path) else {
        die("Cannot connect to the Docker daemon at \(host). Is the docker daemon running?")
    }
    out("fake docker: \(named) answered\n")
    exit(0)
}

func unixSocketAnswers(_ path: String) -> Bool {
    let fd = socket(AF_UNIX, SOCK_STREAM, 0)
    guard fd >= 0 else { return false }
    defer { close(fd) }
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    let bytes = Array(path.utf8.prefix(MemoryLayout.size(ofValue: address.sun_path) - 1))
    withUnsafeMutableBytes(of: &address.sun_path) { raw in for (i, b) in bytes.enumerated() { raw[i] = b } }
    let size = socklen_t(MemoryLayout<sockaddr_un>.size)
    return withUnsafePointer(to: &address) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(fd, $0, size) == 0 } }
}
