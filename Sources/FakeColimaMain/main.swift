import Darwin
import Foundation

setvbuf(stdout, nil, _IOLBF, 0)
closeInheritedDescriptors()
let argv = Array(CommandLine.arguments.dropFirst())
let invokedAs = (CommandLine.arguments[0] as NSString).lastPathComponent

func speed() -> Double { Paths.env["FAKE_COLIMA_SPEED"] == "real" ? 1.0 : 0.0 }
func pause(_ seconds: Double, fast: Double = 0.03) {
    let t = speed() > 0 ? seconds : fast
    if t > 0 { usleep(UInt32(t * 1_000_000)) }
}

/// FAKE_COLIMA_FAIL=<command>:<message>[;<command>:<message>...]
func scriptedFailure(_ command: String) -> String? {
    guard let raw = Paths.env["FAKE_COLIMA_FAIL"] else { return nil }
    for spec in raw.split(separator: ";") {
        guard let colon = spec.firstIndex(of: ":") else { continue }
        if spec[..<colon] == command { return String(spec[spec.index(after: colon)...]) }
    }
    return nil
}

func usage() -> Never {
    out("""
    Container runtimes on macOS with minimal setup (fake, version \(fakeVersion))

    Usage:
      colima [command]

    Available Commands:
      delete      delete and teardown Colima
      help        Help about any command
      list        list instances
      restart     restart Colima
      ssh         SSH into the VM
      start       start Colima
      status      show the status of Colima
      stop        stop Colima
      version     print the version of Colima

    Flags:
      -h, --help               help for colima
      -p, --profile string     profile name, for multiple instances (default "default")
      -v, --verbose            enable verbose log
          --version            version for colima

    """)
    exit(0)
}

if ["limactl", "krunkit", "brew", "docker"].contains(invokedAs) { runEngineTool(invokedAs, argv) }

guard let command = argv.first(where: { !$0.hasPrefix("-") }) ?? (argv.contains("--version") ? "version" : nil) else {
    _ = Paths.home()
    usage()
}
_ = Paths.home() // refuses to continue outside a private COLIMA_HOME
let rest: [String] = {
    var r = argv
    if let i = r.firstIndex(of: command) { r.remove(at: i) }
    return r
}()

/// The profile: `-p`/`--profile`, or the first positional (`colima stop work`), as real Colima; both given and different is an error.
func profileOf(_ f: Flags) -> String {
    func norm(_ n: String) -> String { n == "colima" ? "default" : n }
    let flag = f.string("profile").map(norm)
    let positional = f.positional.first.map(norm)
    if let flag, let positional, flag != positional {
        die("profile given twice: --profile \(flag) and \(positional)")
    }
    return flag ?? positional ?? "default"
}

func findMachine(_ name: String) -> Machine? { withStateLock { loadState().machines.first { $0.name == name } } }

func failIfScripted(_ cmd: String) {
    if let m = scriptedFailure(cmd) { die(m) }
}

// Scenario error: every command but version and help fails, as every call fails in DeskFakes' error world.
if loadScenario() == "error", !["version", "help", "--help"].contains(command) {
    die("fake colima fails every command (scenario error)")
}

switch command {
case "version":
    out("colima version \(fakeVersion)\ngit commit: fake0000\n\nruntime: docker\narch: \(hostArch())\nclient: v27.3.1\nserver: v27.3.1\n")
case "help", "--help":
    usage()
case "list": cmdList(parseFlags(rest, spec: ["json": (.bool, "j")], command: "list"))
case "status": cmdStatus(parseFlags(rest, spec: ["json": (.bool, "j"), "extended": (.bool, "e")], command: "status"))
case "start": cmdStart(parseFlags(rest, spec: startFlagSpec, command: "start"), restarting: false)
case "stop": cmdStop(parseFlags(rest, spec: ["force": (.bool, "f")], command: "stop"), quiet: false)
case "restart": cmdRestart(parseFlags(rest, spec: startFlagSpec, command: "restart"))
case "delete": cmdDelete(parseFlags(rest, spec: ["force": (.bool, "f"), "data": (.bool, nil)], command: "delete"))
case "ssh": cmdSSH(parseFlags(rest, spec: [:], command: "ssh"))
default:
    FileHandle.standardError.write(Data("Error: unknown command \"\(command)\" for \"colima\"\nRun 'colima --help' for usage.\n".utf8))
    exit(1)
}
