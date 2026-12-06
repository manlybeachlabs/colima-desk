import Darwin
import Foundation

// fake-colima answers as `limactl`, `krunkit` and `brew` too when linked under those names (Scripts/fake/env.sh), so the engine
// capability (D-039) and Install Krunkit run on the fakes. Knobs:
//   FAKE_LIMA_KRUNKIT=0       `limactl info` lists no krunkit driver
//   FAKE_KRUNKIT=ok|missing   missing: the linked `krunkit` fails `--version` (as not installed) until the fake brew installs it
//   FAKE_BREW_FAIL=1          the fake `brew install krunkit` fails after its first lines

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
    case "brew":
        guard args.first == "install", args.dropFirst().contains("krunkit") else { die("fake brew: only `brew install krunkit` is answered") }
        let lines = ["==> Tapping slp/krunkit", "==> Fetching downloads for: krunkit",
                     "==> Fetching dependencies for slp/krunkit/krunkit: libkrun-efi, virglrenderer",
                     "==> Pouring libkrun-efi--1.19.4.arm64_sequoia.bottle.tar.gz",
                     "==> Pouring krunkit--1.3.2.arm64_sequoia.bottle.tar.gz"]
        for (i, line) in lines.enumerated() {
            out(line + "\n")
            pause(0.6, fast: 0.15)
            if i == 1, Paths.env["FAKE_BREW_FAIL"] == "1" {
                FileHandle.standardError.write(Data("Error: krunkit: Failed to download resource (fake)\n".utf8))
                exit(1)
            }
        }
        // The fake krunkit appears next to the fake tools (a link to this program) and answers from now on.
        let folder = fakeBinFolder()
        let target = folder + "/krunkit"
        if !FileManager.default.isExecutableFile(atPath: target) {
            let me = URL(fileURLWithPath: CommandLine.arguments[0].contains("/") ? CommandLine.arguments[0] : folder + "/brew").resolvingSymlinksInPath().path
            do { try FileManager.default.createSymbolicLink(atPath: target, withDestinationPath: me) } catch { die("fake brew: \(error.localizedDescription)") }
        }
        FileManager.default.createFile(atPath: folder + "/" + krunkitMarker, contents: Data())
        out("🍺  /opt/homebrew/Cellar/krunkit/1.3.2: 9 files, 1.4MB\n")
        exit(0)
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
