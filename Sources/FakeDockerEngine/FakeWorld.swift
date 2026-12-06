import Foundation

public enum FakeScenario: String, CaseIterable {
    case empty, noColima = "no-colima", allStopped = "all-stopped", busy20 = "busy-20", compose3 = "compose-3", k8sOn = "k8s-on", error
    /// The engine of `work` in the two-running scenario, and the 200-container list (A6 fixtures).
    case twoRunning = "two-running", busy200 = "busy-200"
    /// Docker Desktop's engine for Migrate from Docker Desktop (D-042): a Compose project `store` of two containers on its network, the volume
    /// `uploads` with files, images of which two are also on busy-20's `default` (so the sheet lists them as already there).
    case dockerDesktop = "docker-desktop"
}

/// Result of a world operation: success or an engine error with an HTTP status.
public enum FakeResult<T> {
    case ok(T)
    case fail(Int, String)
}

public struct MachineInfo {
    public var profile = "default"
    public var cpus = 4
    public var memory: Int64 = 6_442_450_944
    public var arch = "aarch64"
    public init(profile: String = "default", cpus: Int = 4, memory: Int64 = 6_442_450_944, arch: String = "aarch64") {
        self.profile = profile; self.cpus = cpus; self.memory = memory; self.arch = arch
    }
}

/// The in-memory state behind one fake Docker Engine.
public final class FakeWorld: @unchecked Sendable {
    public let scenario: FakeScenario
    /// FAKE_DOCKER_FAIL=<name>: reading the image, volume or container of this name fails (Migrate's fail-one knob).
    public var failName: String?
    public let machine: MachineInfo
    /// Time source. Tests pass a fixed clock for golden files.
    public var now: () -> Date

    let cond = NSCondition()
    public internal(set) var containers: [FakeContainer] = []
    public internal(set) var images: [FakeImage] = []
    public internal(set) var volumes: [FakeVolume] = []
    public internal(set) var networks: [FakeNetwork] = []
    public internal(set) var events: [FakeEvent] = []
    var execs: [String: FakeExec] = [:]
    var statsTick = 0
    var counter = 0
    var shutdown = false

    public init(scenario: FakeScenario, machine: MachineInfo = MachineInfo(), now: @escaping () -> Date = { Date() }) {
        self.scenario = scenario
        self.machine = machine
        self.now = now
        seed()
    }

    // MARK: Locking helpers

    func locked<T>(_ body: () -> T) -> T {
        cond.lock(); defer { cond.unlock() }
        return body()
    }

    func signal() { cond.broadcast() }

    /// A big engine for the smoke of long lists (FAKE_DOCKER_BULK): `volumes` extra named volumes (bulk-vol-1…) and `networks` extra networks (bulk-net-1…).
    public func addBulk(volumes count: Int, networks networkCount: Int) {
        locked {
            let made = now()
            for i in 1...max(count, 1) where count > 0 {
                volumes.append(FakeVolume(name: "bulk-vol-\(i)", created: made, labels: [:], size: Int64(i) * 4096))
            }
            for i in 1...max(networkCount, 1) where networkCount > 0 {
                networks.append(FakeNetwork(id: String(format: "%064x", 0xB01C000 + i), name: "bulk-net-\(i)", driver: "bridge", created: made,
                                            subnet: "10.\(100 + i / 250).\(i % 250).0/24", gateway: "10.\(100 + i / 250).\(i % 250).1"))
            }
        }
    }

    public func stopStreams() {
        cond.lock(); shutdown = true; cond.broadcast(); cond.unlock()
    }

    var isShutdown: Bool { locked { shutdown } }

    func nextID(_ prefix: String) -> String {
        counter += 1
        return FakeUtil.hash("\(prefix)-\(machine.profile)-\(counter)-\(Int(now().timeIntervalSince1970))")
    }

    // MARK: Events

    func emit(_ type: String, _ action: String, id: String, from: String? = nil, attributes: [String: String] = [:]) {
        events.append(FakeEvent(type: type, action: action, id: id, from: from, attributes: attributes, time: now()))
        cond.broadcast()
    }

    func containerAttributes(_ c: FakeContainer) -> [String: String] {
        var a = c.labels
        a["image"] = c.image
        a["name"] = c.name
        return a
    }

    // MARK: Lookup

    func containerIndex(_ ref: String) -> Int? {
        if let i = containers.firstIndex(where: { $0.id == ref || $0.name == ref || "/" + $0.name == ref }) { return i }
        if ref.count >= 4, let i = containers.firstIndex(where: { $0.id.hasPrefix(ref) }) { return i }
        return nil
    }

    public func container(_ ref: String) -> FakeContainer? {
        locked { containerIndex(ref).map { containers[$0] } }
    }

    func imageIndex(_ ref: String) -> Int? {
        let withTag = ref.contains(":") || ref.hasPrefix("sha256:") ? ref : ref + ":latest"
        if let i = images.firstIndex(where: { $0.id == ref || $0.tags.contains(withTag) || $0.tags.contains(ref) }) { return i }
        let bare = ref.hasPrefix("sha256:") ? String(ref.dropFirst(7)) : ref
        if bare.count >= 4, let i = images.firstIndex(where: { $0.id.dropFirst(7).hasPrefix(bare) }) { return i }
        return nil
    }

    // MARK: Container operations

    public func start(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            if containers[i].state == "running" { return .ok(false) }
            // As dockerd: a paused container is not started, it is unpaused.
            if containers[i].state == "paused" { return .fail(409, "cannot start a paused container, try unpause instead") }
            containers[i].state = "running"
            containers[i].startedAt = now()
            containers[i].exitCode = 0
            containers[i].logs.append(FakeLogLine(date: now(), stream: 1, text: "container started"))
            emit("container", "start", id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(true)
        }
    }

    func finish(_ i: Int, exitCode: Int, signalName: String?) {
        containers[i].state = "exited"
        containers[i].exitCode = exitCode
        containers[i].finishedAt = now()
        var attrs = containerAttributes(containers[i])
        if let signalName { attrs["signal"] = signalName }
        emit("container", "kill", id: containers[i].id, from: containers[i].image, attributes: attrs)
        var dieAttrs = containerAttributes(containers[i])
        dieAttrs["exitCode"] = String(exitCode)
        emit("container", "die", id: containers[i].id, from: containers[i].image, attributes: dieAttrs)
    }

    public func stop(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            if containers[i].state != "running" && containers[i].state != "paused" { return .ok(false) }
            finish(i, exitCode: 0, signalName: "15")
            emit("container", "stop", id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(true)
        }
    }

    public func pause(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            if containers[i].state == "paused" { return .fail(409, "Container \(containers[i].id) is already paused") }
            guard containers[i].state == "running" else { return .fail(409, "Container \(containers[i].id) is not running") }
            containers[i].state = "paused"
            emit("container", "pause", id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(true)
        }
    }

    public func unpause(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            guard containers[i].state == "paused" else { return .fail(409, "Container \(containers[i].id) is not paused") }
            containers[i].state = "running"
            emit("container", "unpause", id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(true)
        }
    }

    /// `SIGHUP`, `hup`, `1` -> `HUP`.
    static func signalName(_ raw: String) -> String {
        let upper = raw.uppercased().hasPrefix("SIG") ? String(raw.uppercased().dropFirst(3)) : raw.uppercased()
        let numbers = ["1": "HUP", "2": "INT", "3": "QUIT", "9": "KILL", "15": "TERM"]
        return numbers[upper] ?? upper
    }

    public func kill(_ ref: String, signal sig: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            guard containers[i].state == "running" else { return .fail(409, "Container \(containers[i].id) is not running") }
            // As a real engine: the signal is delivered, and only the ones that end a process end the container (nginx keeps running on HUP).
            let name = FakeWorld.signalName(sig)
            switch name {
            case "KILL": finish(i, exitCode: 137, signalName: "9")
            case "TERM": finish(i, exitCode: 143, signalName: "15")
            case "INT": finish(i, exitCode: 130, signalName: "2")
            case "QUIT": finish(i, exitCode: 131, signalName: "3")
            default:
                var attrs = containerAttributes(containers[i])
                attrs["signal"] = name
                emit("container", "kill", id: containers[i].id, from: containers[i].image, attributes: attrs)
            }
            return .ok(true)
        }
    }

    public func restart(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            if containers[i].state == "running" { finish(i, exitCode: 0, signalName: "15") }
            containers[i].state = "running"
            containers[i].startedAt = now()
            containers[i].restartCount += 1
            emit("container", "restart", id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(true)
        }
    }

    public func remove(_ ref: String, force: Bool) -> FakeResult<Bool> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            if containers[i].state == "running" && !force {
                return .fail(409, "cannot remove container \"/\(containers[i].name)\": container is running: stop the container before removing or force remove")
            }
            if containers[i].state == "running" { finish(i, exitCode: 137, signalName: "9") }
            let c = containers.remove(at: i)
            emit("container", "destroy", id: c.id, from: c.image, attributes: containerAttributes(c))
            return .ok(true)
        }
    }

    /// `--rm`: deletes every stopped container that asked for it (the engine does this when the container stops).
    @discardableResult
    public func reapAutoRemoved() -> [String] {
        locked {
            let gone = containers.filter { $0.autoRemove == true && $0.state == "exited" }
            for c in gone { emit("container", "destroy", id: c.id, from: c.image, attributes: containerAttributes(c)) }
            containers.removeAll { c in gone.contains { $0.id == c.id } }
            return gone.map(\.id)
        }
    }

    /// `172.30.30.0/24` → `172.30.30.1` (the gateway Docker picks).
    static func firstHost(_ subnet: String) -> String {
        let parts = (subnet.split(separator: "/").first ?? "").split(separator: ".")
        guard parts.count == 4, let last = Int(parts[3]) else { return "" }
        return parts[0..<3].joined(separator: ".") + ".\(last + 1)"
    }

    public func pruneContainers() -> (deleted: [String], reclaimed: Int64) {
        locked {
            var ids: [String] = []
            var bytes: Int64 = 0
            for c in containers where c.state == "exited" || c.state == "created" {
                ids.append(c.id); bytes += c.sizeRw
                emit("container", "destroy", id: c.id, from: c.image, attributes: containerAttributes(c))
            }
            containers.removeAll { ids.contains($0.id) }
            return (ids, bytes)
        }
    }

    public func create(name: String?, body: [String: Any], platform: String? = nil) -> FakeResult<(id: String, warnings: [String])> {
        locked {
            let imageRef = body["Image"] as? String ?? ""
            guard let ii = imageIndex(imageRef) else { return .fail(404, "No such image: \(imageRef)") }
            counter += 1
            let id = FakeUtil.hash("create-\(machine.profile)-\(counter)-\(name ?? "")")
            let cname = name ?? "fake_container_\(counter)"
            if containers.contains(where: { $0.name == cname }) {
                return .fail(409, "Conflict. The container name \"/\(cname)\" is already in use by container \"\(containers.first { $0.name == cname }!.id)\". You have to remove (or rename) that container to be able to reuse that name.")
            }
            var c = FakeContainer(id: id, name: cname, image: imageRef, imageID: images[ii].id, cmd: body["Cmd"] as? [String] ?? ["/bin/sh"], created: now(), state: "created")
            c.labels = body["Labels"] as? [String: String] ?? [:]
            c.env = body["Env"] as? [String] ?? []
            c.tty = body["Tty"] as? Bool ?? false
            let host = body["HostConfig"] as? [String: Any] ?? [:]
            let restart = (host["RestartPolicy"] as? [String: Any])?["Name"] as? String
            let autoRemove = host["AutoRemove"] as? Bool ?? false
            if autoRemove, let restart, !restart.isEmpty, restart != "no" {
                return .fail(400, "conflicting options: cannot specify both --restart and --rm")
            }
            if let entrypoint = body["Entrypoint"] as? [String], !entrypoint.isEmpty { c.entrypoint = entrypoint }
            if let dir = body["WorkingDir"] as? String, !dir.isEmpty { c.workingDir = dir }
            c.restartPolicy = restart.flatMap { $0.isEmpty ? nil : $0 }
            c.autoRemove = autoRemove ? true : nil
            c.privileged = (host["Privileged"] as? Bool ?? false) ? true : nil
            c.platform = platform.flatMap { $0.isEmpty ? nil : $0 }
            if let bindings = host["PortBindings"] as? [String: Any] {
                for (key, value) in bindings.sorted(by: { $0.key < $1.key }) {
                    let parts = key.split(separator: "/")
                    guard let priv = parts.first.flatMap({ Int($0) }) else { continue }
                    let pub = ((value as? [[String: Any]])?.first?["HostPort"] as? String).flatMap { Int($0) }
                    c.ports.append(FakePort(privatePort: priv, publicPort: pub, type: parts.count > 1 ? String(parts[1]) : "tcp"))
                }
            } else if let exposed = body["ExposedPorts"] as? [String: Any] {
                for key in exposed.keys.sorted() {
                    if let priv = key.split(separator: "/").first.flatMap({ Int($0) }) { c.ports.append(FakePort(privatePort: priv, publicPort: nil)) }
                }
            }
            if let mode = host["NetworkMode"] as? String, mode != "default" { c.networks = [mode] }
            for b in host["Binds"] as? [String] ?? [] {
                let p = b.split(separator: ":").map(String.init)
                if p.count >= 2 {
                    let isBind = p[0].hasPrefix("/")
                    c.mounts.append(FakeMount(type: isBind ? "bind" : "volume", name: isBind ? nil : p[0], source: isBind ? p[0] : "/var/lib/docker/volumes/\(p[0])/_data", destination: p[1]))
                    if !isBind, !volumes.contains(where: { $0.name == p[0] }) {
                        volumes.append(FakeVolume(name: p[0], created: now(), labels: [:], size: 0))
                        emit("volume", "create", id: p[0], attributes: ["driver": "local"])
                    }
                }
            }
            c.ip = "172.17.0.\(2 + containers.count)"
            containers.append(c)
            emit("container", "create", id: id, from: imageRef, attributes: containerAttributes(c))
            return .ok((id, []))
        }
    }

    // MARK: Logs and stats

    /// Appends one log line to each running container. Called by the ticker.
    public func tickLogs() {
        locked {
            statsTick += 1
            for i in containers.indices where containers[i].state == "running" {
                let n = containers[i].logs.count
                let stream: UInt8 = n % 9 == 8 ? 2 : 1
                containers[i].logs.append(FakeLogLine(date: now(), stream: stream, text: Self.logText(containers[i], index: n)))
            }
            cond.broadcast()
        }
    }

    static func logText(_ c: FakeContainer, index n: Int) -> String {
        if c.image.hasPrefix("nginx") {
            return "172.17.0.1 - - [05/Dec/2026:10:\(String(format: "%02d", n % 60)):00 +0000] \"GET /\(n) HTTP/1.1\" 200 \(600 + n)"
        }
        if c.image.hasPrefix("postgres") { return "LOG:  checkpoint complete: wrote \(n + 3) buffers" }
        if c.image.hasPrefix("redis") { return "\(n + 1) changes in 60 seconds. Saving..." }
        return n % 9 == 8 ? "WARN slow request id=\(n)" : "INFO \(c.name) handled request \(n)"
    }

    func statsJSON(_ c: FakeContainer, tick: Int) -> [String: Any] {
        let running = c.state == "running"
        // The engine answers a container that is not running with zeros and no counters: no limit, no block I/O, no network.
        if !running && c.state != "paused" {
            return ["read": "0001-01-01T00:00:00Z", "preread": "0001-01-01T00:00:00Z", "name": "/" + c.name, "id": c.id,
                    "num_procs": 0, "pids_stats": [String: Any](), "cpu_stats": ["cpu_usage": ["total_usage": 0], "throttling_data": [String: Any]()],
                    "precpu_stats": ["cpu_usage": ["total_usage": 0], "throttling_data": [String: Any]()],
                    "memory_stats": [String: Any](), "blkio_stats": ["io_service_bytes_recursive": NSNull()], "storage_stats": [String: Any]()]
        }
        let t = Int64(tick)
        let cpuTotal = running ? 1_000_000_000 + Int64(c.cpuSeed) * 5_000_000 * t : 0
        let sys: Int64 = 40_000_000_000_000 + t * Int64(machine.cpus) * 1_000_000_000
        func cpu(_ total: Int64, _ s: Int64) -> [String: Any] {
            ["cpu_usage": ["total_usage": total, "usage_in_kernelmode": total / 4, "usage_in_usermode": total * 3 / 4],
             "system_cpu_usage": s, "online_cpus": machine.cpus,
             "throttling_data": ["periods": 0, "throttled_periods": 0, "throttled_time": 0]]
        }
        let mem: Int64 = running ? 20_000_000 * Int64(c.cpuSeed + 1) + (t % 7) * 100_000 : 0
        let when = now()
        return [
            "read": FakeUtil.iso(when), "preread": FakeUtil.iso(when.addingTimeInterval(-1)),
            "name": "/" + c.name, "id": c.id,
            "num_procs": 0, "pids_stats": ["current": running ? 4 : 0],
            "cpu_stats": cpu(cpuTotal, sys),
            "precpu_stats": cpu(max(0, cpuTotal - Int64(c.cpuSeed) * 5_000_000), sys - Int64(machine.cpus) * 1_000_000_000),
            "memory_stats": ["usage": mem, "limit": c.memLimit, "stats": ["cache": 1_000_000, "inactive_file": 1_000_000, "active_anon": mem]],
            "blkio_stats": ["io_service_bytes_recursive": [["major": 254, "minor": 0, "op": "read", "value": t * 4096], ["major": 254, "minor": 0, "op": "write", "value": t * 8192]]],
            "networks": ["eth0": ["rx_bytes": running ? t * 1500 : 0, "rx_packets": t, "rx_errors": 0, "rx_dropped": 0, "tx_bytes": running ? t * 900 : 0, "tx_packets": t, "tx_errors": 0, "tx_dropped": 0]],
        ]
    }

    func statsSample(_ ref: String) -> [String: Any]? {
        locked { containerIndex(ref).map { statsJSON(containers[$0], tick: statsTick) } }
    }

    // MARK: Images

    public func pullImage(reference: String) -> FakeResult<(ref: String, layers: [String], digest: String, existed: Bool)> {
        locked {
            let name = reference
            if name.contains("doesnotexist") {
                return .fail(404, "pull access denied for \(name.split(separator: ":").first ?? ""), repository does not exist or may require 'docker login': denied: requested access to the resource is denied")
            }
            let existed = imageIndex(name) != nil
            let digest = "sha256:" + FakeUtil.hash("digest-" + name)
            let layers = (0..<3).map { String(FakeUtil.hash("layer\($0)-" + name).prefix(12)) }
            return .ok((name, layers, digest, existed))
        }
    }

    func finishPull(reference: String, digest: String) {
        locked {
            if imageIndex(reference) == nil {
                let repo = reference.split(separator: ":").dropLast().joined(separator: ":")
                images.append(FakeImage(id: "sha256:" + FakeUtil.hash("image-" + reference), tags: [reference], digests: ["\(repo)@\(digest)"], created: now().addingTimeInterval(-86400 * 7), size: 120_000_000))
                emit("image", "pull", id: reference, attributes: ["name": reference])
            }
        }
    }

    public func removeImage(_ ref: String, force: Bool) -> FakeResult<[[String: String]]> {
        locked {
            guard let i = imageIndex(ref) else { return .fail(404, "No such image: \(ref)") }
            let img = images[i]
            let tag = ref.contains(":") ? ref : ref + ":latest"
            if let user = containers.first(where: { $0.imageID == img.id }), !force || user.state == "running" {
                // Like dockerd: a forced remove by tag of an image a running container uses only untags it.
                if force, !ref.hasPrefix("sha256:"), img.tags.contains(tag) {
                    images[i].tags.removeAll { $0 == tag }
                    emit("image", "untag", id: img.id, attributes: ["name": tag])
                    return .ok([["Untagged": tag]])
                }
                return .fail(409, "conflict: unable to delete \(img.id.dropFirst(7).prefix(12)) (cannot be forced) - image is being used by \(user.state == "running" ? "running" : "stopped") container \(user.id.prefix(12))")
            }
            var out: [[String: String]] = []
            // Like dockerd: a delete by id of an image with several tags needs force.
            if !force, img.tags.count > 1, !img.tags.contains(ref), !img.tags.contains(ref.contains(":") ? ref : ref + ":latest") {
                return .fail(409, "conflict: unable to delete \(img.id.dropFirst(7).prefix(12)) (must be forced) - image is referenced in multiple repositories")
            }
            let byTag = !ref.hasPrefix("sha256:") && img.tags.count > 1 && img.tags.contains(ref.contains(":") ? ref : ref + ":latest")
            if byTag {
                let tag = ref.contains(":") ? ref : ref + ":latest"
                images[i].tags.removeAll { $0 == tag }
                out.append(["Untagged": tag])
            } else {
                for t in img.tags { out.append(["Untagged": t]) }
                out.append(["Deleted": img.id])
                images.remove(at: i)
                emit("image", "delete", id: img.id, attributes: ["name": img.id])
            }
            return .ok(out)
        }
    }

    public func pruneImages(dangling: Bool) -> (deleted: [[String: String]], reclaimed: Int64) {
        locked {
            var out: [[String: String]] = []
            var bytes: Int64 = 0
            let used = Set(containers.map(\.imageID))
            for img in images where !used.contains(img.id) && (!dangling || img.tags.isEmpty) {
                for t in img.tags { out.append(["Untagged": t]) }
                out.append(["Deleted": img.id])
                bytes += img.size
            }
            let gone = Set(out.compactMap { $0["Deleted"] })
            images.removeAll { gone.contains($0.id) }
            return (out, bytes)
        }
    }

    // MARK: Volumes

    public func createVolume(name: String?, labels: [String: String]) -> FakeResult<FakeVolume> {
        locked {
            counter += 1
            let n = name ?? FakeUtil.hash("anon-volume-\(counter)")
            if name != nil, !Self.validVolumeName(n) {
                return .fail(400, "create \(n): \"\(n)\" includes invalid characters for a local volume name, only \"[a-zA-Z0-9][a-zA-Z0-9_.-]\" are allowed. If you intended to pass a host directory, use absolute path")
            }
            if let v = volumes.first(where: { $0.name == n }) { return .ok(v) }
            let v = FakeVolume(name: n, created: now(), labels: labels, size: 0)
            volumes.append(v)
            emit("volume", "create", id: n, attributes: ["driver": "local"])
            return .ok(v)
        }
    }

    /// The engine's rule for a local volume name: `[a-zA-Z0-9][a-zA-Z0-9_.-]+`.
    static func validVolumeName(_ name: String) -> Bool {
        name.count >= 2 && name.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || "_.-".contains($0)) } && (name.first.map { $0.isASCII && ($0.isLetter || $0.isNumber) } ?? false)
    }

    func volumeRefCount(_ name: String) -> Int {
        containers.filter { $0.mounts.contains { $0.name == name } }.count
    }

    public func removeVolume(_ name: String, force: Bool) -> FakeResult<Bool> {
        locked {
            guard let i = volumes.firstIndex(where: { $0.name == name }) else { return .fail(404, "get \(name): no such volume") }
            if volumeRefCount(name) > 0, !force {
                return .fail(409, "remove \(name): volume is in use - [\(containers.first { $0.mounts.contains { $0.name == name } }!.id)]")
            }
            volumes.remove(at: i)
            emit("volume", "destroy", id: name, attributes: ["driver": "local"])
            return .ok(true)
        }
    }

    public func pruneVolumes(all: Bool) -> (deleted: [String], reclaimed: Int64) {
        locked {
            let gone = volumes.filter { volumeRefCount($0.name) == 0 && (all || $0.name.count == 64) }
            volumes.removeAll { v in gone.contains { $0.name == v.name } }
            for v in gone { emit("volume", "destroy", id: v.name, attributes: ["driver": "local"]) }
            return (gone.map(\.name), gone.reduce(0) { $0 + $1.size })
        }
    }

    // MARK: Networks

    func networkIndex(_ ref: String) -> Int? {
        if let i = networks.firstIndex(where: { $0.id == ref || $0.name == ref }) { return i }
        if ref.count >= 4, let i = networks.firstIndex(where: { $0.id.hasPrefix(ref) }) { return i }
        return nil
    }

    public func createNetwork(name: String, driver: String, labels: [String: String], ipv6: Bool = false, subnet: String? = nil) -> FakeResult<FakeNetwork> {
        locked {
            if networks.contains(where: { $0.name == name }) { return .fail(409, "network with name \(name) already exists") }
            if let subnet, networks.contains(where: { $0.subnet == subnet }) {
                return .fail(403, "Pool overlaps with other one on this address space")
            }
            counter += 1
            let third = 18 + networks.count
            var n = FakeNetwork(id: FakeUtil.hash("network-\(machine.profile)-\(counter)-\(name)"), name: name, driver: driver, created: now(), subnet: "172.\(third).0.0/16", gateway: "172.\(third).0.1", labels: labels)
            if let subnet {
                n.subnet = subnet
                n.gateway = FakeWorld.firstHost(subnet)
            }
            n.ipv6 = ipv6 ? true : nil
            networks.append(n)
            emit("network", "create", id: n.id, attributes: ["name": name, "type": driver])
            return .ok(n)
        }
    }

    public func removeNetwork(_ ref: String) -> FakeResult<Bool> {
        locked {
            guard let i = networkIndex(ref) else { return .fail(404, "network \(ref) not found") }
            if networks[i].predefined { return .fail(403, "\(networks[i].name) is a pre-defined network and cannot be removed") }
            if containers.contains(where: { $0.networks.contains(networks[i].name) }) {
                return .fail(403, "error while removing network: network \(networks[i].name) id \(networks[i].id) has active endpoints")
            }
            let n = networks.remove(at: i)
            emit("network", "destroy", id: n.id, attributes: ["name": n.name, "type": n.driver])
            return .ok(true)
        }
    }

    public func pruneNetworks() -> [String] {
        locked {
            let gone = networks.filter { n in !n.predefined && !containers.contains(where: { c in c.networks.contains(n.name) }) }
            networks.removeAll { n in gone.contains { $0.id == n.id } }
            for n in gone { emit("network", "destroy", id: n.id, attributes: ["name": n.name, "type": n.driver]) }
            return gone.map(\.name)
        }
    }

    // MARK: Exec

    func createExec(container ref: String, cmd: [String], tty: Bool) -> FakeResult<String> {
        locked {
            guard let i = containerIndex(ref) else { return .fail(404, "No such container: \(ref)") }
            guard containers[i].state == "running" else { return .fail(409, "Container \(containers[i].id) is not running") }
            counter += 1
            let id = FakeUtil.hash("exec-\(counter)-\(ref)")
            execs[id] = FakeExec(id: id, containerID: containers[i].id, cmd: cmd, tty: tty)
            emit("container", "exec_create: " + cmd.joined(separator: " "), id: containers[i].id, from: containers[i].image, attributes: containerAttributes(containers[i]))
            return .ok(id)
        }
    }

    func updateExec(_ id: String, _ body: (inout FakeExec) -> Void) {
        locked { if var e = execs[id] { body(&e); execs[id] = e } }
    }

    func exec(_ id: String) -> FakeExec? { locked { execs[id] } }
}

extension FakeWorld {
    /// `POST /images/load`: each tag becomes an image (an untagged one is named by its id); returns what was loaded.
    func loadImages(tags: [String], size: Int64, arch: String? = nil) -> [String] {
        locked {
            for tag in tags where !tag.hasPrefix("sha256:") {
                let id = "sha256:" + FakeUtil.hash("image-" + tag)
                images.removeAll { $0.tags == [tag] && $0.id != id }
                if !images.contains(where: { $0.id == id }) {
                    images.append(FakeImage(id: id, tags: [tag], digests: [], created: now(), size: max(size, 1 << 20), arch: arch == "arm64" ? nil : arch))
                }
                emit("image", "load", id: id, attributes: ["name": tag])
            }
            return tags
        }
    }

    /// A PUT archive into a volume's mount: the volume holds its files (the Files tab lists them) and grows by the archive's size.
    func putArchive(_ name: String, _ archive: [UInt8]) {
        FakeTree.setVolumeFiles(name, FakeTar.read(archive))
        locked {
            if let i = volumes.firstIndex(where: { $0.name == name }) { volumes[i].size += Int64(archive.count) }
        }
    }

    /// Files unpacked into a volume through a helper's root (Migrate's copy): the volume holds them and grows by the archive's size.
    func putFiles(_ name: String, _ files: [String: [UInt8]], size: Int64) {
        FakeTree.setVolumeFiles(name, files)
        locked {
            if let i = volumes.firstIndex(where: { $0.name == name }) { volumes[i].size += size }
        }
    }
}
