import DeskBackend
import DeskKit
import Foundation

/// Fake ports for the backend's unit tests: recorded output (Golden), a call log, failures and holds on demand.

struct FakeFailure: Error, LocalizedError {
    var message: String
    var errorDescription: String? { message }
}

actor FakeColima: ColimaPort {
    var machines: [Machine]
    var calls: [String] = []
    /// Operations (`start:work`) that wait until released.
    var held: Set<String> = []
    /// Operations that fail with this error.
    var failures: [String: any Error] = [:]
    var configs: [String: MachineConfig] = [:]
    /// `--activate` of each start, restart and create/edit: `start:default:true` (T7).
    var activations: [String] = []

    init(machines: [Machine] = Golden.machines) {
        self.machines = machines
    }

    func hold(_ key: String) { held.insert(key) }
    func setKubernetes(_ name: String, _ on: Bool) {
        if let index = machines.firstIndex(where: { $0.name == name }) { machines[index].kubernetes = on }
    }
    func release(_ key: String) { held.remove(key) }
    func fail(_ key: String, with error: any Error) { failures[key] = error }
    func count(_ prefix: String) -> Int { calls.filter { $0.hasPrefix(prefix) }.count }

    private func perform(_ key: String, progress: ProgressLine, lines: [String] = Golden.colimaStartLines) async throws {
        calls.append(key)
        for line in lines.prefix(2) { progress(line) }
        while held.contains(key) { try await Task.sleep(for: .milliseconds(5)) }
        if let failure = failures[key] { throw failure }
        for line in lines.dropFirst(2) { progress(line) }
    }

    private func set(_ name: String, _ status: MachineStatus) {
        guard let index = machines.firstIndex(where: { $0.name == name }) else { return }
        machines[index].status = status
        machines[index].dockerSocket = status == .running ? "/tmp/dk-test/\(name)/docker.sock" : nil
    }

    func list() async throws -> [Machine] {
        calls.append("list")
        if let failure = failures["list"] { throw failure }
        // Like `colima list --json`: no Docker socket, Kubernetes or address; `status` has them.
        return machines.map { machine in
            var listed = machine
            listed.dockerSocket = nil
            listed.kubernetes = false
            listed.address = nil
            return listed
        }
    }

    func status(_ name: String) async throws -> Machine {
        calls.append("status:\(name)")
        guard let machine = machines.first(where: { $0.name == name }) else { throw FakeFailure(message: "colima \(name) does not exist") }
        return machine
    }

    func config(_ name: String) async throws -> MachineConfig {
        configs[name] ?? MachineConfig(name: name)
    }

    func start(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws {
        try await perform("start:\(name)", progress: progress)
        activations.append("start:\(name):\(activate)")
        set(name, .running)
    }

    func start(config: MachineConfig, progress: @escaping ProgressLine) async throws {
        try await perform("create:\(config.name)", progress: progress)
        activations.append("config:\(config.name):\(config.activate)")
        configs[config.name] = config
        if !machines.contains(where: { $0.name == config.name }) {
            machines.append(Machine(name: config.name, status: .stopped, cpus: config.cpus, kubernetes: config.kubernetes))
        }
        setKubernetes(config.name, config.kubernetes)
        set(config.name, .running)
    }

    func stop(_ name: String, force: Bool, progress: @escaping ProgressLine) async throws {
        try await perform(force ? "stop-force:\(name)" : "stop:\(name)", progress: progress, lines: ["INFO[0000] stopping colima", "INFO[0003] done"])
        set(name, .stopped)
    }

    func restart(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws {
        try await perform("restart:\(name)", progress: progress)
        activations.append("restart:\(name):\(activate)")
        set(name, .running)
    }

    func delete(_ name: String, withData: Bool, progress: @escaping ProgressLine) async throws {
        try await perform("delete:\(name)\(withData ? ":data" : "")", progress: progress, lines: ["INFO[0000] deleting colima", "INFO[0001] done"])
        machines.removeAll { $0.name == name }
    }

    func usage(_ name: String) async throws -> VMUsage {
        VMUsage(cpuPercent: 12.5, memoryUsedBytes: 1 << 30, memoryTotalBytes: 8 << 30, uptimeSeconds: 600)
    }

    func version() async throws -> String { "0.10.3" }

    func shell(_ name: String, size: TerminalSize) async throws -> any TerminalSession {
        calls.append("shell:\(name)")
        return FakeSession()
    }
}

struct FakeSession: TerminalSession {
    var output: AsyncThrowingStream<[UInt8], any Error> { AsyncThrowingStream { $0.yield(Array("$ ".utf8)); $0.finish() } }
    func write(_ bytes: [UInt8]) async throws {}
    func resize(_ size: TerminalSize) async throws {}
    func exitCode() async -> Int32? { 0 }
    func close() async {}
}

actor FakeDocker: DockerPort {
    var containerList: [Container] = Golden.containers
    var imageList: [ContainerImage] = [ContainerImage(id: "sha256:aaa", tags: ["nginx:1.27"], sizeBytes: 190_000_000, created: Date(timeIntervalSince1970: 0))]
    var volumeList: [Volume] = [Volume(name: "shop_db", created: Date(timeIntervalSince1970: 0))]
    var networkList: [Network] = [Network(id: "n1", name: "bridge", created: Date(timeIntervalSince1970: 0)), Network(id: "n2", name: "shop_default", created: Date(timeIntervalSince1970: 0))]
    var calls: [String] = []
    var failures: [String: any Error] = [:]
    private var eventSinks: [AsyncThrowingStream<ContainerEvent, any Error>.Continuation] = []
    var eventStreamsOpened = 0

    func fail(_ key: String, with error: any Error) { failures[key] = error }
    func count(_ key: String) -> Int { calls.filter { $0 == key }.count }

    private func call(_ key: String) throws {
        calls.append(key)
        if let failure = failures[key] { throw failure }
    }

    /// Sends an event to every open event stream.
    func emit(_ event: ContainerEvent) { for sink in eventSinks { sink.yield(event) } }
    /// Ends every open event stream with an error.
    func breakEvents() {
        for sink in eventSinks { sink.finish(throwing: FakeFailure(message: "connection reset")) }
        eventSinks = []
    }
    var openEventStreams: Int { eventSinks.count }

    private func addSink(_ sink: AsyncThrowingStream<ContainerEvent, any Error>.Continuation) {
        eventSinks.append(sink)
        eventStreamsOpened += 1
    }

    func info() async throws -> EngineInfo {
        try call("info")
        return EngineInfo(version: "27.3.1", apiVersion: "1.47", os: "Ubuntu 24.04", kernel: "6.8.0", containers: containerList.count)
    }

    func diskUsage() async throws -> DiskUsage {
        try call("diskUsage")
        return DiskUsage(imagesBytes: 190_000_000)
    }

    func containers() async throws -> [Container] {
        try call("containers")
        return containerList
    }

    func inspect(_ id: String) async throws -> ContainerDetails {
        try call("inspect")
        guard let container = containerList.first(where: { $0.id == id }) else {
            throw DeskError(.containerNotFound, "No container \(id)")
        }
        return ContainerDetails(container: container)
    }

    private(set) var lastSignal: String?
    func kill(_ id: String, signal: String?) async throws {
        lastSignal = signal
        try await perform(.kill, on: id)
    }

    func perform(_ action: ContainerAction, on id: String) async throws {
        try call("\(action.rawValue):\(id)")
        guard let index = containerList.firstIndex(where: { $0.id == id }) else { throw DeskError(.containerNotFound, "No container \(id)") }
        // As the engine: a paused container is unpaused, not started.
        if action == .start, containerList[index].state == .paused { throw DeskError(.inUse, "cannot start a paused container, try unpause instead") }
        containerList[index].state = switch action {
        case .stop, .kill: .exited
        case .pause: .paused
        default: .running
        }
    }

    func setContainers(_ containers: [Container]) { containerList = containers }
    func states() -> [String: ContainerState] { Dictionary(uniqueKeysWithValues: containerList.map { ($0.name, $0.state) }) }
    func performed() -> [String] { calls.filter { !["containers", "inspect"].contains($0) } }

    func remove(_ id: String, force: Bool) async throws {
        try call("remove:\(id)")
        containerList.removeAll { $0.id == id }
    }

    nonisolated func logs(_ id: String, options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> {
        AsyncThrowingStream {
            $0.yield(LogLine(text: "listening on :80"))
            $0.yield(LogLine(stream: .stderr, text: "warning: slow"))
            $0.finish()
        }
    }

    nonisolated func events() -> AsyncThrowingStream<ContainerEvent, any Error> {
        let (stream, continuation) = AsyncThrowingStream.makeStream(of: ContainerEvent.self)
        Task { await self.addSink(continuation) }
        return stream
    }

    func exec(_ id: String, command: [String], size: TerminalSize) async throws -> any TerminalSession {
        try call("exec:\(command.joined(separator: " "))")
        return FakeSession()
    }

    nonisolated func stats(_ id: String) -> AsyncThrowingStream<ContainerStats, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                while !Task.isCancelled {
                    continuation.yield(ContainerStats(containerID: id, time: Date(), cpuPercent: 1.5, memoryBytes: 50 << 20))
                    try? await Task.sleep(for: .milliseconds(10))
                }
                continuation.finish()
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    func listDirectory(_ id: String, path: String) async throws -> [FileEntry] {
        try call("ls:\(path)")
        return [FileEntry(path: "/etc", name: "etc", kind: .directory)]
    }

    func readFile(_ id: String, path: String, maxBytes: Int) async throws -> Data {
        try call("read:\(path)")
        return Data("hello\n".utf8.prefix(maxBytes))
    }

    func images() async throws -> [ContainerImage] {
        try call("images")
        return imageList
    }

    nonisolated func pull(_ reference: String) -> AsyncThrowingStream<PullProgress, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                await self.record("pull:\(reference)")
                continuation.yield(PullProgress(status: "Pulling from library/nginx"))
                continuation.yield(PullProgress(layer: "abc123", status: "Downloading", currentBytes: 50, totalBytes: 100))
                continuation.yield(PullProgress(layer: "abc123", status: "Pull complete", currentBytes: 100, totalBytes: 100))
                continuation.yield(PullProgress(status: "Status: Downloaded newer image for \(reference)"))
                await self.addImage(reference)
                continuation.finish()
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    private func record(_ key: String) { calls.append(key) }
    private func addImage(_ reference: String) {
        imageList.append(ContainerImage(id: "sha256:\(reference)", tags: [reference], sizeBytes: 1, created: Date()))
    }

    func removeImage(_ id: String, force: Bool) async throws {
        try call("rmi:\(id)")
        imageList.removeAll { $0.id == id }
    }

    func pruneImages(all: Bool) async throws -> PruneResult {
        try call("pruneImages")
        return PruneResult(deleted: ["sha256:dangling"], reclaimedBytes: 1000)
    }

    func volumes() async throws -> [Volume] {
        try call("volumes")
        return volumeList
    }

    func createVolume(_ name: String) async throws -> Volume {
        try call("createVolume:\(name)")
        let volume = Volume(name: name, created: Date())
        volumeList.append(volume)
        return volume
    }

    func removeVolume(_ name: String, force: Bool) async throws {
        try call("removeVolume:\(name)")
        volumeList.removeAll { $0.name == name }
    }

    func pruneVolumes() async throws -> PruneResult {
        try call("pruneVolumes")
        return PruneResult()
    }

    func networks() async throws -> [Network] {
        try call("networks")
        return networkList
    }

    func createNetwork(_ name: String, driver: String) async throws -> Network {
        try call("createNetwork:\(name):\(driver)")
        let network = Network(id: "n-\(name)", name: name, driver: driver, created: Date())
        networkList.append(network)
        return network
    }

    func removeNetwork(_ id: String) async throws {
        try call("removeNetwork:\(id)")
        networkList.removeAll { $0.id == id }
    }

    func pruneNetworks() async throws -> PruneResult {
        try call("pruneNetworks")
        return PruneResult()
    }
}

actor FakeKube: KubePort {
    var calls: [String] = []
    var forwards: [String: PortForward] = [:]

    func namespaces(context: String) async throws -> [String] {
        calls.append("namespaces@\(context)")
        return ["default", "kube-system"]
    }

    func pods(context: String, namespace: String?) async throws -> [Pod] {
        calls.append("pods@\(context)")
        let all = [Pod(namespace: "default", name: "web-1", phase: "Running", ready: 1, total: 1, created: Date(timeIntervalSince1970: 0)),
                   Pod(namespace: "kube-system", name: "coredns-1", phase: "Running", ready: 1, total: 1, created: Date(timeIntervalSince1970: 0))]
        return all.filter { namespace == nil || $0.namespace == namespace }
    }

    func services(context: String, namespace: String?) async throws -> [KubeService] {
        calls.append("services@\(context)")
        return [KubeService(namespace: "default", name: "web", ports: [KubeServicePort(port: 80, targetPort: "80")], created: Date(timeIntervalSince1970: 0))]
    }

    nonisolated func logs(context: String, namespace: String, pod: String, container: String?) -> AsyncThrowingStream<LogLine, any Error> {
        AsyncThrowingStream { $0.yield(LogLine(text: "pod \(pod) up")); $0.finish() }
    }

    func delete(context: String, kind: KubeObjectKind, namespace: String, name: String) async throws {
        calls.append("delete:\(kind.rawValue):\(namespace)/\(name)@\(context)")
    }

    func portForward(context: String, namespace: String, service: String, remotePort: Int, localPort: Int?) async throws -> PortForward {
        calls.append("forward:\(service)@\(context)")
        let forward = PortForward(id: "pf-\(service)", machine: "", namespace: namespace, service: service, localPort: localPort ?? 18080, remotePort: remotePort)
        forwards[forward.id] = forward
        return forward
    }

    func stopPortForward(_ id: String) async throws {
        calls.append("unforward:\(id)")
        forwards[id] = nil
    }

    func portForwards() async -> [PortForward] {
        let answer = forwards.values.sorted { $0.localPort < $1.localPort }
        if holdNextListing {
            // Answers what it read before the hold, as a kubectl adapter whose answer arrives after a forward started meanwhile.
            holdNextListing = false
            await withCheckedContinuation { held = $0 }
        }
        return answer
    }

    var holdNextListing = false
    var held: CheckedContinuation<Void, Never>?
    func holdListing() { holdNextListing = true }
    var listingHeld: Bool { held != nil }
    func releaseListing() { held?.resume(); held = nil }

    var failures: [String: String] = [:]
    func portForwardFailure(_ id: String) async -> String? { failures[id] }
    /// kubectl of the forward exits by itself.
    func die(_ id: String, said: String) { forwards[id] = nil; failures[id] = said }

    func stopAllPortForwards() async {
        calls.append("unforward-all")
        forwards.removeAll()
    }
}

actor FakeSystem: SystemPort {
    var settings = DeskSettings()
    var launch = false
    var currentDocker = "colima"
    var docker: Set<String> = ["default", "colima"]
    var choice: String?
    var restored: [String] = []

    func colimaPath() async -> String? { "/opt/homebrew/bin/colima" }
    func hostResources() async throws -> HostResources { HostResources(cpuCount: 10, memoryBytes: 32 << 30, diskFreeBytes: 500 << 30) }
    func dockerContexts() async throws -> [DeskContext] {
        docker.sorted().map { DeskContext(name: $0, endpoint: "unix:///tmp/\($0).sock", isCurrent: $0 == currentDocker) }
    }
    func useDockerContext(_ name: String) async throws { currentDocker = name }
    func dockerChoice() async -> String? { choice }
    func setDockerChoice(_ name: String?) async { choice = name }
    func restoreColimaContext(_ profile: String) async throws {
        let name = DockerContextNaming.contextName(of: profile)
        restored.append(name); docker.insert(name); currentDocker = name
    }
    /// Colima's stop: `docker context rm --force <ctx>` (docker goes back to `default`).
    func removeContext(_ name: String) { docker.remove(name); if currentDocker == name { currentDocker = "default" } }
    func setChoice(_ name: String?) { choice = name }
    func setCurrent(_ name: String) { currentDocker = name }
    func kubeContexts() async throws -> [DeskContext] { [DeskContext(name: "colima", endpoint: "https://127.0.0.1:6443", isCurrent: true)] }
    func useKubeContext(_ name: String) async throws {}
    func loadSettings() async throws -> DeskSettings { settings }
    func saveSettings(_ settings: DeskSettings) async throws { self.settings = settings }
    func launchAtLogin() async throws -> Bool { launch }
    func setLaunchAtLogin(_ on: Bool) async throws { launch = on }
}

/// A backend on fresh fake ports, with a fast poll policy.
struct Rig {
    let colima: FakeColima
    let docker: FakeDocker
    let kube: FakeKube
    let system: FakeSystem
    let backend: Backend

    static let fast = PollPolicy(active: .milliseconds(40), idle: .milliseconds(400), operating: .milliseconds(10),
                                 eventDebounce: .milliseconds(50), usage: .milliseconds(20), fresh: .milliseconds(0))

    init(policy: PollPolicy = Rig.fast, machines: [Machine] = Golden.machines) {
        let colima = FakeColima(machines: machines)
        let docker = FakeDocker()
        let kube = FakeKube()
        let system = FakeSystem()
        self.colima = colima
        self.docker = docker
        self.kube = kube
        self.system = system
        backend = Backend(colima: colima, docker: { _ in docker }, kube: kube, system: system, policy: policy)
    }

    var clients: DeskClients { backend.clients }
}

/// Waits until `condition` holds, polling every 5 ms, for at most `timeout`.
func eventually(_ timeout: Duration = .seconds(2), _ condition: @Sendable () async -> Bool) async -> Bool {
    let deadline = ContinuousClock.now + timeout
    while ContinuousClock.now < deadline {
        if await condition() { return true }
        try? await Task.sleep(for: .milliseconds(5))
    }
    return await condition()
}
