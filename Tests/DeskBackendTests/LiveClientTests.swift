import DeskBackend
import DeskKit
import Foundation
import Testing

/// Every live client answers through the backend's ports (backend-S19).
@Suite struct LiveClientTests {
    @Test
    func CASE_BKD_19_machines() async throws {
        let rig = Rig()
        let machines = rig.clients.machines
        #expect(try await machines.list().count == 2)
        #expect(try await machines.details("default").status == .running)
        #expect(try await machines.config("work").name == "work")
        #expect(try await machines.version() == "0.10.3")
        #expect(try await machines.usage("default").cpuPercent == 12.5)
        await #expect(throws: DeskError.machineNotRunning("work")) { try await machines.usage("work") }
        #expect(try await machines.engineInfo("default").version == "27.3.1")
        #expect(try await machines.diskUsage("default").imagesBytes == 190_000_000)
        try await machines.create(MachineConfig(name: "dev", cpus: 3, kubernetes: true))
        #expect(await rig.colima.calls.contains("create:dev"))
        #expect(try await machines.details("dev").status == .running)
        try await machines.edit(MachineConfig(name: "dev", cpus: 4))
        try await machines.restart("dev")
        try await machines.stop("dev")
        try await machines.delete("dev", true)
        #expect(try await machines.list().map(\.name) == ["default", "work"])
        let kinds = await rig.clients.operations.current().map(\.kind)
        #expect(kinds == [.create, .edit, .restart, .stop, .delete])
    }

    @Test
    func CASE_BKD_19_createExistingMachineIsRefused() async throws {
        let rig = Rig()
        await #expect(throws: DeskError.self) { try await rig.clients.machines.create(MachineConfig(name: "work")) }
        #expect(await rig.colima.count("create") == 0)
    }

    /// Colima reads `colima` as `default` and `colima-x` as `x`: such a name is never created, and an operation by alias reaches the real machine (b-rev-1-02).
    @Test
    func CASE_BKD_19_colimaAliasNamesAreRefused() async throws {
        let rig = Rig()
        for name in ["colima", "colima-work", "colima-dev"] {
            await #expect(throws: DeskError.self) { try await rig.clients.machines.create(MachineConfig(name: name)) }
        }
        #expect(await rig.colima.count("create") == 0)
        try await rig.clients.machines.stop("colima")
        #expect(await rig.colima.count("stop:default") == 1)
    }

    /// The file system ignores case: `Default` and `WORK` would write into the configs of `default` and `work` (m3-rev-1-01).
    /// A new name follows the sheet's rule: lower case letters, digits, dashes.
    @Test
    func CASE_BKD_19_upperCaseAndOddNamesAreRefused() async throws {
        let rig = Rig()
        for name in ["Default", "WORK", "café", "a_b", "a.b", "-x"] {
            await #expect(throws: DeskError.self) { try await rig.clients.machines.create(MachineConfig(name: name)) }
        }
        #expect(await rig.colima.count("create") == 0)
    }

    /// Force stop is reachable (b-rev-1-10).
    @Test
    func CASE_BKD_19_forceStop() async throws {
        let rig = Rig()
        try await rig.clients.machines.forceStop("default")
        #expect(await rig.colima.count("stop-force:default") == 1)
    }

    @Test
    func CASE_BKD_19_containers() async throws {
        let rig = Rig()
        let containers = rig.clients.containers
        let list = try await containers.list("default")
        #expect(ComposeProject.group(list).projects.map(\.name) == ["shop"])
        let redis = "a1b2c3d4e5f60003"
        #expect(try await containers.inspect("default", redis).container.name == "redis")
        try await containers.start("default", redis)
        #expect(await rig.backend.store.state[machine: "default"]?.containers.first { $0.id == redis }?.state == .running)
        try await containers.stop("default", redis)
        try await containers.restart("default", redis)
        try await containers.kill("default", redis)
        try await containers.remove("default", redis, true)
        #expect(await rig.backend.store.state[machine: "default"]?.containers.count == 2)
        var lines: [String] = []
        for try await line in containers.logs("default", "a1b2c3d4e5f60001", LogOptions()) { lines.append(line.text) }
        #expect(lines == ["listening on :80", "warning: slow"])
        await #expect(throws: DeskError.machineNotRunning("work")) {
            for try await _ in containers.logs("work", "x", LogOptions()) {}
        }
    }

    @Test
    func CASE_BKD_19_execAndArchive() async throws {
        let rig = Rig()
        _ = try await rig.clients.exec.container("default", "a1b2c3d4e5f60001", [], TerminalSize())
        #expect(await rig.docker.calls.contains("exec:/bin/sh"))
        _ = try await rig.clients.exec.machine("default", TerminalSize())
        #expect(await rig.colima.calls.contains("shell:default"))
        #expect(try await rig.clients.archive.list("default", "c", "/").map(\.name) == ["etc"])
        #expect(try await rig.clients.archive.read("default", "c", "/etc/motd", 3) == Data("hel".utf8))
    }

    @Test
    func CASE_BKD_19_stats() async throws {
        let rig = Rig()
        var container: ContainerStats?
        for try await sample in rig.clients.stats.container("default", "c1") { container = sample; break }
        #expect(container?.containerID == "c1")
        var tick: [ContainerStats] = []
        for try await samples in rig.clients.stats.all("default") where samples.count == 2 { tick = samples; break }
        #expect(tick.map(\.containerID) == ["a1b2c3d4e5f60001", "a1b2c3d4e5f60002"])
        var usage: VMUsage?
        for try await sample in rig.clients.stats.machine("default") { usage = sample; break }
        #expect(usage?.memoryTotalBytes == 8 << 30)
    }

    /// L-22: the all-containers stats stream re-reads the list when containers start or stop.
    @Test
    func CASE_BKD_24_statsAllFollowsStartAndStop() async throws {
        let rig = Rig()
        var seen: [[String]] = []
        var third: Container?
        for try await samples in rig.clients.stats.all("default") {
            let ids = samples.map(\.containerID)
            seen.append(ids)
            if seen.count == 1 {
                #expect(ids == ["a1b2c3d4e5f60001", "a1b2c3d4e5f60002"])
                let stopped = try await rig.docker.containers().first { $0.state != .running }
                third = stopped
                if let stopped {
                    try await rig.docker.perform(.start, on: stopped.id)
                    await rig.docker.emit(ContainerEvent(action: "start", id: stopped.id, time: Date()))
                }
            }
            if let third, ids.contains(third.id) { break }
            if seen.count > 200 { break }
        }
        let started = try #require(third)
        #expect(seen.last?.contains(started.id) == true)
    }

    @Test
    func CASE_BKD_19_imagesVolumesNetworks() async throws {
        let rig = Rig()
        #expect(try await rig.clients.images.list("default").count == 1)
        try await rig.clients.images.remove("default", "sha256:aaa", false)
        #expect(try await rig.clients.images.prune("default", false).deleted == ["sha256:dangling"])
        #expect(try await rig.clients.volumes.create("default", "data").name == "data")
        #expect(try await rig.clients.volumes.list("default").count == 2)
        try await rig.clients.volumes.remove("default", "data", false)
        _ = try await rig.clients.volumes.prune("default")
        #expect(try await rig.clients.networks.create("default", "back", "").driver == "bridge")
        try await rig.clients.networks.remove("default", "n-back")
        _ = try await rig.clients.networks.prune("default")
        #expect(await rig.backend.store.state[machine: "default"]?.networks.count == 2)
        let kinds = await rig.clients.operations.current().map(\.kind)
        #expect(kinds == [.prune, .prune, .prune])
    }

    @Test
    func CASE_BKD_19_kube() async throws {
        var machines = Golden.machines
        machines.append(Machine(name: "k8s", status: .running, kubernetes: true, dockerSocket: "/tmp/dk-test/k8s/docker.sock"))
        let rig = Rig(machines: machines)
        let kube = rig.clients.kube
        #expect(try await kube.namespaces("k8s") == ["default", "kube-system"])
        #expect(try await kube.pods("k8s", "default").count == 1)
        #expect(try await kube.services("k8s", nil).first?.name == "web")
        var lines: [String] = []
        for try await line in kube.logs("k8s", "default", "web-1", nil) { lines.append(line.text) }
        #expect(lines == ["pod web-1 up"])
        try await kube.delete("k8s", .pod, "default", "web-1")
        let forward = try await kube.portForward("k8s", "default", "web", 80, nil)
        #expect(forward.machine == "k8s" && forward.localPort == 18080)
        #expect(try await kube.portForwards() == [forward])
        try await kube.stopPortForward(forward.id)
        #expect(try await kube.portForwards().isEmpty)
        #expect(await rig.kube.calls.allSatisfy { !$0.contains("@") || $0.hasSuffix("@colima-k8s") })
    }

    @Test
    func CASE_BKD_19_contextSettingsSystem() async throws {
        let rig = Rig()
        #expect(try await rig.clients.context.dockerContexts().first { $0.isCurrent }?.name == "colima")
        try await rig.clients.context.useDocker("default")
        #expect(try await rig.clients.context.dockerContexts().first { $0.isCurrent }?.name == "default")
        #expect(try await rig.clients.context.kubeContexts().count == 1)
        try await rig.clients.context.useKube("colima")
        var settings = try await rig.clients.settings.load()
        settings.refreshSeconds = 10
        try await rig.clients.settings.save(settings)
        #expect(try await rig.clients.settings.load().refreshSeconds == 10)
        settings.refreshSeconds = 0
        await #expect(throws: DeskError.self) { try await rig.clients.settings.save(settings) }
        try await rig.clients.settings.setLaunchAtLogin(true)
        #expect(try await rig.clients.settings.launchAtLogin())
        #expect(try await rig.clients.system.colimaPath() == "/opt/homebrew/bin/colima")
        #expect(try await rig.clients.system.hostResources().cpuCount == 10)
    }

    @Test
    func CASE_BKD_19_liveDockerPortForwardsEveryAreaToItsAdapter() async throws {
        // Volumes and networks reach their adapters (DockerVolumes, DockerNetworks): a missing socket is Docker unreachable, not "not built yet".
        let port = LiveDockerPort(socketPath: "/tmp/dk-test/none.sock")
        for call in [{ _ = try await port.volumes() }, { _ = try await port.networks() }] as [@Sendable () async throws -> Void] {
            do {
                try await call()
                Issue.record("expected an error")
            } catch let error as DeskError {
                #expect(error.code == .dockerUnreachable)
            }
        }
    }
}

@Suite struct LiveFactoryTests {
    @Test
    func CASE_BKD_19_liveBackendWiresTheLandedAdapters() async throws {
        // Built only, never called: a call would look for colima on this Mac.
        let backend = Backend.live(environment: ["PATH": "/nonexistent", "COLIMA_PATH": "/nonexistent/colima", "HOME": "/tmp/dk-bkd-test"])
        #expect(backend.colima != nil && backend.kube != nil && backend.system != nil && backend.docker != nil)
    }
}
