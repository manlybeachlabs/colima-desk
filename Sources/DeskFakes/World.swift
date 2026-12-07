import ConcurrencyExtras
import DeskKit
import Foundation

/// The one in-memory fake world behind every client: `--backend fake`, previews, snapshots and reducer tests.
/// State changes like the real thing (start goes starting → running, delete removes, pull shows progress), only faster.
/// Each area keeps its state and its client in `World+<Area>.swift`; the area owners extend those files.
///
///     let world = World(scenario: .busy20)
///     withDependencies { world.clients.install(into: &$0) } operation: { ... }
public actor World {
    public let scenario: Scenario
    /// How long a lifecycle step takes (start, stop, pull steps). `.zero` in tests.
    public let delay: Duration
    /// The interval of streams that tick (stats, followed logs).
    public let tick: Duration

    // Shared state of every area.
    var colimaInstalled = true
    /// Every call fails (scenario `error`).
    var failing = false
    var machines: [FakeMachine] = []
    var operations: [DeskOperation] = []
    var operationListeners: [UUID: AsyncStream<[DeskOperation]>.Continuation] = [:]
    var settings = DeskSettings()
    /// The system's login item (separate from the saved settings, as in the real app).
    var loginItem = false
    var dockerContexts: [DeskContext] = []
    /// The person's choice for docker commands (T7), as the live store keeps it.
    var dockerChoice: String?
    var kubeContexts: [DeskContext] = []
    var portForwards: [PortForward] = []
    var nextLocalPort = 18080
    /// The engines new machines may use (D-039); not checked unless set, so tests that only create the default machine read as before.
    var engineCapability: EngineCapability = .notChecked
    /// The docker command is installed (D-040); scenario no-colima has neither Colima nor docker until the fake brew installs them.
    var dockerInstalled = true
    /// Homebrew is installed (the tools step's Install); false: the commands to copy.
    var brewInstalled = true
    /// `brew install <formula>` fails for this tool (nil: every install works).
    var failingInstall: DeskTool?

    /// `currentDockerContext` names the Docker context that starts as the current one (default: the first Colima one), so a run can start with
    /// Docker not on Colima (first run's "Switch to Colima" step).
    public init(scenario: Scenario = .busy20, delay: Duration = .milliseconds(400), tick: Duration = .seconds(1), currentDockerContext: String? = nil) {
        self.scenario = scenario
        self.delay = delay
        self.tick = tick
        let seed = World.seed(scenario)
        self.colimaInstalled = seed.colimaInstalled
        self.dockerInstalled = seed.colimaInstalled
        self.failing = seed.failing
        self.machines = seed.machines
        // Colima writes a machine's Docker context when it starts and removes it when it stops (seen on the real tools, M4r): running machines only.
        self.dockerContexts = seed.machines.filter { $0.machine.status == .running }.map { World.dockerContext(of: $0.machine.name) }
            + [DeskContext(name: "default", endpoint: "unix:///var/run/docker.sock")]
        if let name = currentDockerContext, let index = dockerContexts.firstIndex(where: { $0.name == name }) { dockerContexts[index].isCurrent = true }
        else if let first = dockerContexts.indices.first { dockerContexts[first].isCurrent = true }
        self.kubeContexts = seed.machines.filter { $0.machine.kubernetes }.map { DeskContext(name: World.kubeContext($0.machine.name), endpoint: "https://127.0.0.1:6443", isCurrent: true) }
    }

    /// Every client, answered by this world.
    public nonisolated var clients: DeskClients {
        DeskClients(machines: .fake(self), containers: .fakeWithCreate(self), exec: .fake(self), stats: .fake(self), archive: .fake(self), images: .fake(self),
                    volumes: .fake(self), networks: .fake(self), kube: .fake(self), context: .fake(self), settings: .fake(self), system: .fake(self),
                    operations: .fake(self), engine: .fake(self))
    }

    /// Makes this world the `previewValue` of every client.
    public nonisolated func installAsPreview() {
        clients.installAsPreview()
    }

    // MARK: Helpers every area uses

    /// Fails when the scenario is `error`.
    func check() throws {
        if failing { throw DeskError(.commandFailed, "The fake world fails every call (scenario error)", recovery: "Run with another scenario") }
    }

    func checkColima() throws {
        try check()
        if !colimaInstalled { throw DeskError.colimaNotInstalled }
    }

    func index(of name: String) throws -> Int {
        try checkColima()
        guard let index = machines.firstIndex(where: { $0.machine.name == name }) else { throw DeskError.machineNotFound(name) }
        return index
    }

    /// The index of a running machine (Docker and Kubernetes calls need one).
    func running(_ name: String) throws -> Int {
        let index = try index(of: name)
        guard machines[index].machine.status == .running else { throw DeskError.machineNotRunning(name) }
        return index
    }

    func pause() async {
        if delay > .zero { try? await Task.sleep(for: delay) }
    }

    nonisolated static func socketPath(_ machine: String) -> String { "/tmp/colima-desk-fake/\(machine)/docker.sock" }
    nonisolated static func dockerContext(of machine: String) -> DeskContext {
        DeskContext(name: machine == "default" ? "colima" : "colima-\(machine)", endpoint: "unix://\(World.socketPath(machine))")
    }

    nonisolated static func kubeContext(_ machine: String) -> String { machine == "default" ? "colima" : "colima-\(machine)" }

    /// A stream that runs `body` in a task and ends it when the consumer stops.
    nonisolated func stream<Element: Sendable>(_ body: @escaping @Sendable (AsyncThrowingStream<Element, any Error>.Continuation) async throws -> Void) -> AsyncThrowingStream<Element, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    try await body(continuation)
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}

/// One machine of the fake world with everything inside it.
struct FakeMachine: Sendable {
    var machine: Machine
    var config: MachineConfig
    var containers: [Container] = []
    var images: [ContainerImage] = []
    var volumes: [Volume] = []
    var networks: [Network] = []
    var pods: [Pod] = []
    var services: [KubeService] = []
    var bootTime = Fake.epoch
}

/// Fixed values that keep the fake world the same on every run (snapshots compare pictures).
enum Fake {
    /// The command a container of this image runs (what `docker inspect` shows): the server of the image, behind its entrypoint script.
    static func command(image: String) -> [String] {
        let name = image.split(separator: ":").first.map(String.init) ?? image
        switch name.split(separator: "/").last.map(String.init) ?? name {
        case "mysql": return ["docker-entrypoint.sh", "mysqld"]
        case "postgres": return ["docker-entrypoint.sh", "postgres"]
        case "redis": return ["docker-entrypoint.sh", "redis-server"]
        case "nginx": return ["/docker-entrypoint.sh", "nginx", "-g", "daemon off;"]
        default: return ["/docker-entrypoint.sh"]
        }
    }

    /// A counter that only grows, with a smooth uneven rate: the integral of `base * (1 + depth * sin(t / period))`.
    static func cumulative(_ t: Double, base: Double, depth: Double, period: Double) -> Double {
        base * (t + depth * period * (cos(0) - cos(t / period)))
    }

    /// 2026-12-01 09:00 UTC.
    static let epoch = Date(timeIntervalSince1970: 1_764_579_600)

    static func ago(_ seconds: Double) -> Date { epoch.addingTimeInterval(-seconds) }

    /// A deterministic 64-hex id from a seed string.
    static func id(_ seed: String) -> String {
        var out = ""
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        var round: UInt64 = 0
        while out.count < 64 {
            for byte in (seed + String(round)).utf8 {
                hash ^= UInt64(byte)
                hash = hash &* 0x100_0000_01b3
            }
            out += String(format: "%016llx", hash)
            round += 1
        }
        return String(out.prefix(64))
    }
}

// MARK: - Scenarios

extension World {
    struct Seed {
        var colimaInstalled = true
        var failing = false
        var machines: [FakeMachine] = []
    }

    static func seed(_ scenario: Scenario) -> Seed {
        switch scenario {
        case .empty:
            return Seed()
        case .noColima:
            return Seed(colimaInstalled: false)
        case .allStopped:
            var busy = busyMachines()
            for index in busy.indices {
                busy[index].machine.status = .stopped
                busy[index].machine.dockerSocket = nil
                for c in busy[index].containers.indices where busy[index].containers[c].state.isRunning {
                    busy[index].containers[c].state = .exited
                    busy[index].containers[c].status = "Exited (0) 2 hours ago"
                }
            }
            return Seed(machines: busy)
        case .busy20:
            return Seed(machines: busyMachines())
        case .compose3:
            return Seed(machines: [compose3Machine()])
        case .k8sOn:
            return Seed(machines: [k8sMachine()])
        case .busy200:
            return Seed(machines: busy200Machines())
        case .twoRunning:
            return Seed(machines: twoRunningMachines())
        case .error:
            return Seed(failing: true, machines: busyMachines())
        }
    }

    /// `busy-20`: `default` running with 20 containers (3 Compose projects and 6 loose), 12 images, 6 volumes, 4 networks; `work` stopped.
    static func busyMachines() -> [FakeMachine] {
        var main = FakeMachine(
            machine: Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: socketPath("default"), address: "192.168.106.2"),
            config: MachineConfig(name: "default", cpus: 4, memoryGiB: 8, diskGiB: 100, networkAddress: true)
        )
        main.containers = busyContainers()
        main.images = busyImages(main.containers)
        main.volumes = busyVolumes()
        main.networks = busyNetworks(main.containers)
        let work = FakeMachine(
            machine: Machine(name: "work", status: .stopped, cpus: 2, memoryBytes: 4 << 30, diskBytes: 60 << 30, runtime: .docker),
            config: MachineConfig(name: "work", cpus: 2, memoryGiB: 4, diskGiB: 60)
        )
        return [main, work]
    }

    static func compose3Machine() -> FakeMachine {
        var main = FakeMachine(
            machine: Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, dockerSocket: socketPath("default")),
            config: MachineConfig(name: "default", cpus: 4, memoryGiB: 8, diskGiB: 100)
        )
        main.containers = busyContainers().filter { $0.composeProject != nil }
        main.images = busyImages(main.containers).filter { !$0.isDangling && $0.containers > 0 }
        main.volumes = busyVolumes().filter { $0.composeProject != nil }
        main.networks = busyNetworks(main.containers)
        return main
    }

    static func k8sMachine() -> FakeMachine {
        var main = FakeMachine(
            machine: Machine(name: "default", status: .running, cpus: 4, memoryBytes: 8 << 30, diskBytes: 100 << 30, kubernetes: true, dockerSocket: socketPath("default")),
            config: MachineConfig(name: "default", cpus: 4, memoryGiB: 8, diskGiB: 100, kubernetes: true, kubernetesVersion: "v1.33.4+k3s1")
        )
        main.containers = busyContainers().filter { $0.composeProject == nil }
        main.images = busyImages(main.containers).filter { $0.containers > 0 }
        main.containers += k8sSystemContainers()
        main.networks = busyNetworks([])
        main.pods = k8sPods()
        main.services = k8sServices()
        return main
    }
}
