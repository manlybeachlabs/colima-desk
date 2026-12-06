import FakeDockerEngine
import Foundation

// fake-dockerd --socket <path> [--scenario <name>] [--profile <name>] [--cpus N] [--memory BYTES] [--state <file>]
// --state: the engine's objects are read from the file when it exists (instead of the scenario's seed) and written to it when the daemon
// stops, with every container stopped, as a machine's containers survive a stop of the machine.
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
// FAKE_DOCKER_FAIL=<name>: reading the image, volume or container of this name fails (Migrate from Docker Desktop's fail-one knob).
world.failName = (value("--fail") ?? env["FAKE_DOCKER_FAIL"]).flatMap { $0.isEmpty ? nil : $0 }
// FAKE_DOCKER_BULK=<n>: n extra volumes and 3n/8 extra networks, for the smoke of long lists.
if let bulk = env["FAKE_DOCKER_BULK"].flatMap(Int.init), bulk > 0 { world.addBulk(volumes: bulk, networks: bulk * 3 / 8) }
let statePath = value("--state")
if let statePath { world.restore(from: statePath) }
let tick = env["FAKE_DOCKER_TICK"].flatMap(Double.init) ?? 1.0
let server = FakeDockerServer(socketPath: socket, world: world, tickInterval: tick)
/// Stops the server, keeps the engine's objects for the next start and leaves.
func shutdown() -> Never {
    server.stop()
    if let statePath { world.save(to: statePath) }
    exit(0)
}
// FAKE_DOCKER_WARMUP=<seconds>: Docker refuses every connection for that long after it starts (the gap between Colima running and Docker answering).
if let warmup = env["FAKE_DOCKER_WARMUP"].flatMap(Double.init), warmup > 0 { server.warm(for: warmup) }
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
        if !FileManager.default.fileExists(atPath: socket) { shutdown() }
        if !server.isActive(within: idleSeconds) { shutdown() }
    }
}
guardThread.start()
FileHandle.standardOutput.write(Data("fake-dockerd ready on \(socket) scenario=\(scenario.rawValue)\n".utf8))
signal(SIGTERM, SIG_IGN)
let term = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
term.setEventHandler { shutdown() }
term.resume()
signal(SIGINT, SIG_IGN)
let intr = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
intr.setEventHandler { shutdown() }
intr.resume()
dispatchMain()
