import FakeDockerEngine
import Foundation

// fake-dockerd --socket <path> [--scenario <name>] [--profile <name>] [--cpus N] [--memory BYTES]
let args = Array(CommandLine.arguments.dropFirst())
func value(_ name: String) -> String? {
    guard let i = args.firstIndex(of: name), i + 1 < args.count else { return nil }
    return args[i + 1]
}
let env = ProcessInfo.processInfo.environment
guard let socket = value("--socket") ?? env["FAKE_DOCKER_SOCKET"] else {
    FileHandle.standardError.write(Data("usage: fake-dockerd --socket <path> [--scenario name] [--profile name]\n".utf8))
    exit(2)
}
let scenarioName = value("--scenario") ?? env["FAKE_DOCKER_SCENARIO"] ?? "empty"
guard let scenario = FakeScenario(rawValue: scenarioName) else {
    FileHandle.standardError.write(Data("unknown scenario \(scenarioName); known: \(FakeScenario.allCases.map(\.rawValue).joined(separator: ", "))\n".utf8))
    exit(2)
}
let machine = MachineInfo(
    profile: value("--profile") ?? "default",
    cpus: value("--cpus").flatMap(Int.init) ?? 4,
    memory: value("--memory").flatMap(Int64.init) ?? 6_442_450_944
)
let world = FakeWorld(scenario: scenario, machine: machine)
let tick = env["FAKE_DOCKER_TICK"].flatMap(Double.init) ?? 1.0
let server = FakeDockerServer(socketPath: socket, world: world, tickInterval: tick)
do { try server.start() } catch {
    FileHandle.standardError.write(Data("fake-dockerd: \(error.localizedDescription)\n".utf8))
    exit(1)
}
// Orphan guard: leave when the socket file is gone (machine stopped, folder removed) or after FAKE_DOCKER_IDLE_MINUTES
// (default 30) without any client.
let idleSeconds = (env["FAKE_DOCKER_IDLE_MINUTES"].flatMap(Double.init) ?? 30) * 60
let guardThread = Thread {
    while true {
        Thread.sleep(forTimeInterval: 1)
        if !FileManager.default.fileExists(atPath: socket) { server.stop(); exit(0) }
        if !server.isActive(within: idleSeconds) { server.stop(); exit(0) }
    }
}
guardThread.start()
FileHandle.standardOutput.write(Data("fake-dockerd ready on \(socket) scenario=\(scenario.rawValue)\n".utf8))
signal(SIGTERM, SIG_IGN)
let term = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
term.setEventHandler { server.stop(); exit(0) }
term.resume()
signal(SIGINT, SIG_IGN)
let intr = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
intr.setEventHandler { server.stop(); exit(0) }
intr.resume()
dispatchMain()
