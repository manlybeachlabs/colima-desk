import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// Unit tests of every adapter call on recorded colima output (Golden/).
@Suite struct ColimaAdapterTests {
    static let runningList: ColimaScriptedRunner.Reply = { args in
        switch args.first {
        case "list": (0, colimaGolden("list.ndjson"), "")
        case "status": (0, colimaGolden("status-running.json"), "")
        case "version": (0, colimaGolden("version.txt"), "")
        default: nil
        }
    }

    @Test func CASE_COLIMA_01_listParsesEveryMachine() async throws {
        let runner = ColimaScriptedRunner(reply: Self.runningList)
        let machines = try await ColimaCLI.scripted(runner).list()
        #expect(runner.recorded == [["list", "--json"]])
        #expect(machines.map(\.name) == ["default", "work"])
        #expect(machines[0].status == .running && machines[0].cpus == 4 && machines[0].memoryBytes == 8 << 30)
        #expect(machines[0].address == "192.168.64.2" && machines[0].runtime == .docker)
        #expect(machines[1].status == .stopped && machines[1].runtime == .containerd && machines[1].address == nil)
    }

    @Test func CASE_COLIMA_02_listEmpty() async throws {
        let runner = ColimaScriptedRunner { _ in (0, "", "") }
        #expect(try await ColimaCLI.scripted(runner).list().isEmpty)
    }

    @Test func CASE_COLIMA_03_notInstalled() async throws {
        let cli = ColimaCLI.scripted(ColimaScriptedRunner { _ in nil }, installed: false)
        for call in [{ _ = try await cli.list() }, { _ = try await cli.version() }, { try await cli.start("x", activate: false) { _ in } }] as [@Sendable () async throws -> Void] {
            await #expect(throws: DeskError.colimaNotInstalled) { try await call() }
        }
    }

    @Test func CASE_COLIMA_04_locatorOrder() {
        let present: Set<String> = ["/opt/homebrew/bin/colima", "/usr/local/bin/colima", "/custom/bin/colima", "/home/me/bin/colima"]
        let locator = ExecutableLocator(pathVariable: "/home/me/bin:/usr/bin", homeDirectory: "/home/me", isExecutable: { present.contains($0) })
        #expect(locator.locateColima(override: "/custom/bin/colima")?.path == "/custom/bin/colima")
        #expect(locator.locateColima(override: "/nope/colima") == nil)
        #expect(locator.locateColima(override: "~/bin/colima")?.path == "/home/me/bin/colima")
        #expect(locator.locateColima(override: nil)?.path == "/home/me/bin/colima")
        let homebrew = ExecutableLocator(pathVariable: "/usr/bin", homeDirectory: "/home/me", isExecutable: { present.contains($0) })
        #expect(homebrew.locateColima(override: "  ")?.path == "/opt/homebrew/bin/colima")
        let none = ExecutableLocator(pathVariable: "", homeDirectory: "/home/me", isExecutable: { _ in false })
        #expect(none.locateColima(override: nil) == nil)
    }

    @Test func CASE_COLIMA_04_pinnedEnvironmentNeverTriesDefaultFolders() {
        let present: Set<String> = ["/opt/homebrew/bin/colima", "/usr/local/bin/colima"]
        // COLIMA_PATH set (even to a missing file) or DESK_NO_DEFAULT_COLIMA=1: only the pinned path and PATH are tried.
        let pinned = ExecutableLocator(pathVariable: "/usr/bin", homeDirectory: "/home/me", useDefaultFolders: false, isExecutable: { present.contains($0) })
        #expect(pinned.locateColima(override: nil) == nil)
        #expect(pinned.locateColima(override: "/missing/colima") == nil)
        #expect(ColimaPathLocator.noDefaultColima(["COLIMA_PATH": "/missing/colima"]))
        #expect(ColimaPathLocator.noDefaultColima(["DESK_NO_DEFAULT_COLIMA": "1"]))
        #expect(!ColimaPathLocator.noDefaultColima(["PATH": "/usr/bin"]))
        let system = ColimaPathLocator(environment: HostEnvironment(variables: ["PATH": "/usr/bin", "COLIMA_PATH": "/missing/colima"], home: "/home/me"), isExecutable: { present.contains($0) })
        #expect(system.findColima(chosen: nil) == nil)
    }

    @Test func CASE_COLIMA_05_statusRunning() async throws {
        let runner = ColimaScriptedRunner(reply: Self.runningList)
        let machine = try await ColimaCLI.scripted(runner).status("default")
        #expect(runner.recorded.last == ["status", "--profile", "default", "--json"])
        #expect(machine.status == .running && machine.vmType == .vz && machine.mountType == .virtiofs && machine.kubernetes)
        #expect(machine.dockerSocket == "/tmp/dk/default/docker.sock")
    }

    @Test func CASE_COLIMA_06_statusNotRunning() async throws {
        let runner = ColimaScriptedRunner { args in
            args.first == "status" ? (1, "", colimaGolden("status-notrunning.stderr")) : Self.runningList(args)
        }
        let cli = ColimaCLI.scripted(runner)
        let work = try await cli.status("work")
        #expect(work.status == .stopped && work.name == "work")
        await #expect(throws: DeskError.machineNotFound("ghost")) { try await cli.status("ghost") }
    }

    @Test func CASE_COLIMA_07_version() async throws {
        #expect(try await ColimaCLI.scripted(ColimaScriptedRunner(reply: Self.runningList)).version() == "0.10.3")
        let odd = ColimaScriptedRunner { _ in (0, "hello", "") }
        await #expect(throws: DeskError.self) { try await ColimaCLI.scripted(odd).version() }
    }

    @Test func CASE_COLIMA_08_startProgress() async throws {
        let runner = ColimaScriptedRunner { _ in (0, "", colimaGolden("start.stderr")) }
        let lines = Lines()
        try await ColimaCLI.scripted(runner).start("work", activate: false) { lines.add($0) }
        // --save-config=false: a start from Desk never writes `autoActivate: false` into the person's colima.yaml (m3-rev-1-02).
        #expect(runner.recorded == [["start", "--profile", "work", "--activate=false", "--save-config=false"]])
        // Colima's lines as printed: the queue reads the step from `context=` (ux-r1-create-03).
        #expect(lines.all.compactMap(ColimaOutputParser.logMessage) == ["starting colima [profile=work]", "starting ...", "done"])
        #expect(lines.all[1].hasSuffix("context=vm"))
    }

    /// The step of a line comes from its `context=` and its words; the words are tidied; a percentage is a fraction (ux-r1-create-03, -04).
    @Test func CASE_COLIMA_23_progressLineStepAndWords() {
        let docker = ColimaOutputParser.progress(#"time="t" level=info msg="starting ..." context=docker"#)
        #expect(docker == .init(text: "Starting docker…", step: .docker, fraction: nil))
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="creating and starting ..." context=vm"#)?.step == .vm)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="provisioning ..." context=containerd"#)?.step == .docker)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="starting ..." context=kubernetes"#)?.step == .kubernetes)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="downloading disk image ..." context=vm"#)?.step == .download)
        let bar = ColimaOutputParser.progress("  126.00 MiB / 300.00 MiB [=====>------] 42.00% 12.1 MiB/s")
        #expect(bar?.step == .download)
        #expect(bar?.fraction == 0.42)
        #expect(ColimaOutputParser.progress("10%")?.fraction == 0.1)
        // `docker context create`'s two lines while Colima provisions Docker (media/real): the name alone is no words, the second is the
        // "Set up docker commands" step (EV3-01).
        #expect(ColimaOutputParser.progress("colima-work") == nil)
        #expect(ColimaOutputParser.progress("Successfully created context \"colima-work\"")?.step == .dockerCommands)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="starting colima [profile=work]""#) == .init(text: "Starting colima [profile=work]"))
        #expect(ColimaOutputParser.progress("INFO[0000] runtime: docker")?.text == "Runtime: docker")
        #expect(ColimaOutputParser.progress("INFO[0012] provisioning ...                               context=docker")
            == .init(text: "Provisioning docker…", step: .docker))
        #expect(ColimaOutputParser.progress(#"time="t" level=fatal msg="boom""#) == nil)
        #expect(ColimaOutputParser.progress("   ") == nil)
    }

    /// Colima 0.10's k3s lines (environment/container/kubernetes) belong to the Kubernetes steps, never the Linux image download (T3, owner 2).
    @Test func CASE_COLIMA_37_k3sLinesAreTheKubernetesSteps() {
        let download = ColimaOutputParser.progress(#"time="t" level=info msg="downloading and installing ..." context=kubernetes"#)
        #expect(download == .init(text: "Downloading and installing Kubernetes…", step: .kubernetesDownload))
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="installing ..." context=kubernetes"#)?.step == .kubernetesDownload)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="loading oci images ..." context=kubernetes"#) == .init(text: "Loading oci images…", step: .kubernetesDownload))
        // Colima prints "provisioning" before it downloads and installs k3s: the download step, never a jump to step 4 and back (ev-or1).
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="provisioning ..." context=kubernetes"#)?.step == .kubernetesDownload)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="updating config ..." context=kubernetes"#)?.step == .kubernetes)
        // The disk image is still the Linux image.
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="downloading disk image ..." context=vm"#)?.step == .download)
    }

    /// The k3s download measured from Colima's cache: every file that grew since the start counts (the program, then its images, each
    /// renamed when done), read only.
    @Test func CASE_COLIMA_38_k3sAmountAddsUpTheCacheFiles() throws {
        let dir = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("k3s-cache-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        try Data(count: 10).write(to: dir.appendingPathComponent("old-image"))
        let baseline = ColimaImageCache.sizes(in: dir)
        #expect(ColimaImageCache.grownTotal(in: dir, since: baseline) == nil)
        try Data(count: 1_000).write(to: dir.appendingPathComponent("k3s"))
        try Data(count: 400).write(to: dir.appendingPathComponent("images.downloading"))
        #expect(ColimaImageCache.grownTotal(in: dir, since: baseline) == 1_400)
        #expect(ColimaImageCache.growing(in: dir, since: baseline) != nil)
    }

    /// Colima's latest line in plain words (item 7): Lima's `( n/5) 🕐 SSH connection` lines, `[hostagent]`, `context=vm` with no emoji and
    /// no `time=`; Lima's boot lines belong to the machine step, its image lines to the download (the raw no-terminal transcript of 0.10.3).
    @Test func CASE_COLIMA_25_limaLinesInPlainWordsAndTheirSteps() {
        let wait = ColimaOutputParser.progress(#"time="2026-12-06T11:10:52+07:00" level=info msg="( 1/5) 🕐 SSH connection (essential)""#)
        #expect(wait == .init(text: "Waiting for SSH connection (1 of 5)", step: .vm), "\(String(describing: wait))")
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="( 2/5) ✅ User session to be ready for SSH""#)?.text == "User session to be ready for SSH ready (2 of 5)")
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="[hostagent] Guest agent is running""#) == .init(text: "Guest agent is running", step: .vm))
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="creating and starting ..." context=vm"#) == .init(text: "Creating and starting the machine…", step: .vm))
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="Starting the instance `colima-x` with internal VM driver `vz`""#)?.step == .vm)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="Decompressing the image (b099)""#)?.step == .download)
        #expect(ColimaOutputParser.progress(#"time="t" level=info msg="READY. Run `limactl shell colima-x` to open the shell.""#)?.text == "Machine ready")
        let raw = colimaGolden("first-start-no-tty.txt")
        let texts = raw.split(separator: "\n").compactMap { ColimaOutputParser.progress(String($0))?.text }
        #expect(texts.count > 20)
        #expect(texts.allSatisfy { !$0.contains("time=") && !$0.contains("🕐") && !$0.contains("✅") && !$0.hasPrefix("[hostagent]") }, "\(texts)")
        #expect(texts.last == "Done")
    }

    /// The download amount is read from the newest file growing in Colima's cache (read only); an old file that does not grow is not it.
    @Test func CASE_COLIMA_26_imageCacheMeasuresTheGrowingFile() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cache-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        try Data(count: 1000).write(to: dir.appendingPathComponent("old-image"))
        let baseline = ColimaImageCache.sizes(in: dir)
        #expect(ColimaImageCache.growing(in: dir, since: baseline) == nil)
        try Data(count: 5000).write(to: dir.appendingPathComponent("b0992ab8"))
        #expect(ColimaImageCache.growing(in: dir, since: baseline) == 5000)
        #expect(ColimaImageCache.folder(environment: ["HOME": "/tmp/h"])?.path == "/tmp/h/Library/Caches/colima/caches")
        #expect(ColimaImageCache.folder(environment: ["HOME": "/tmp/h", "DESK_COLIMA_CACHE_DIR": "/tmp/dk-x/cache"])?.path == "/tmp/dk-x/cache")
    }

    /// The Logs tab's files of a profile: Colima's daemon log, Lima's host agent log and the boot console, in COLIMA_HOME and LIMA_HOME
    /// (`colima` for `default`); the tail drops a cut first line; a missing file reads as not there (parity M2).
    @Test func CASE_COLIMA_27_logFilesOfAProfile() throws {
        let env = ["COLIMA_HOME": "/tmp/h/colima", "LIMA_HOME": "/tmp/h/lima"]
        #expect(ColimaLogFiles.files(profile: "default", environment: env).map(\.url.path)
            == ["/tmp/h/colima/default/daemon/daemon.log", "/tmp/h/lima/colima/ha.stderr.log", "/tmp/h/lima/colima/serial.log"])
        #expect(ColimaLogFiles.files(profile: "work", environment: ["COLIMA_HOME": "/tmp/h/colima"])[1].url.path == "/tmp/h/colima/_lima/colima-work/ha.stderr.log")
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("logs-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir.appending(path: "work/daemon"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let long = (1...5000).map { "line \($0) " + String(repeating: "x", count: 40) }.joined(separator: "\n") + "\n"
        try long.write(to: dir.appending(path: "work/daemon/daemon.log"), atomically: true, encoding: .utf8)
        let logs = ColimaLogFiles.read(profile: "work", environment: ["COLIMA_HOME": dir.path])
        #expect(logs[0].exists && logs[0].lines.count == ColimaLogFiles.tailLines && logs[0].lines.last?.hasPrefix("line 5000 ") == true)
        #expect(logs[0].lines.allSatisfy { $0.hasPrefix("line ") })
        #expect(!logs[1].exists && logs[1].lines.isEmpty)
    }

    /// The machine's process on the Mac: Lima's host agent pid in `<LIMA_HOME>/colima[-<profile>]/ha.pid` (default `<COLIMA_HOME>/_lima`), read
    /// with its CPU time and memory; no pid file is a plain-words error (parity M2).
    @Test func CASE_COLIMA_35_hostAgentProcessOfAProfile() throws {
        #expect(LimaHostAgent.pidFile(profile: "default", environment: ["COLIMA_HOME": "/tmp/h/colima", "LIMA_HOME": "/tmp/h/lima"]).path == "/tmp/h/lima/colima/ha.pid")
        #expect(LimaHostAgent.pidFile(profile: "work", environment: ["COLIMA_HOME": "/tmp/h/colima"]).path == "/tmp/h/colima/_lima/colima-work/ha.pid")
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("ha-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let env = ["COLIMA_HOME": dir.path]
        #expect(throws: DeskError.self) { try LimaHostAgent.sample(profile: "default", environment: env) }
        try FileManager.default.createDirectory(at: dir.appending(path: "_lima/colima"), withIntermediateDirectories: true)
        try "\(getpid())\n".write(to: dir.appending(path: "_lima/colima/ha.pid"), atomically: true, encoding: .utf8)
        let first = try LimaHostAgent.sample(profile: "default", environment: env)
        #expect(first.pid == getpid() && first.memoryBytes > 0 && first.cpuTimeNanos > 0)
        var x = 0.0
        for i in 0..<2_000_000 { x += sin(Double(i)) }
        let second = try LimaHostAgent.sample(profile: "default", environment: env)
        #expect(x != 0.5 && second.cpuTimeNanos >= first.cpuTimeNanos && second.wallNanos > first.wallNanos)
        let cpu = MachineStatsMath.cpuPercent(from: first, to: second) ?? -1
        #expect(cpu >= 0 && cpu < 100 * Double(ProcessInfo.processInfo.activeProcessorCount) + 1)
    }

    /// The image file that stops growing at about its size means Colima unpacks it: `stalled` is called once (item 11); one that stops far
    /// from the size (a slow network) is not.
    @Test func CASE_COLIMA_28_aStalledFullDownloadMeansUnpacking() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("stall-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let stalls = LockIsolatedCount()
        let task = Task {
            await ColimaImageCache.watch(dir, interval: .milliseconds(20), stallAfter: .milliseconds(150), expectedBytes: 10_000,
                                         report: { _ in }, stalled: { stalls.add() })
        }
        try Data(count: 5_000).write(to: dir.appendingPathComponent("img"))
        try await Task.sleep(for: .milliseconds(400))
        #expect(stalls.value == 0, "half the size: still downloading")
        try Data(count: 9_800).write(to: dir.appendingPathComponent("img"))
        try await Task.sleep(for: .milliseconds(500))
        task.cancel()
        #expect(stalls.value == 1)
    }

    /// A running machine the list gives without a socket gets the one in its profile folder (item 12: no "Not available" after done).
    @Test func CASE_COLIMA_29_runningMachineSocketFromItsFolder() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("sock-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir.appending(path: "default"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        FileManager.default.createFile(atPath: dir.appending(path: "default/docker.sock").path, contents: nil)
        let cli = ColimaCLI(locate: { nil }, environment: ["COLIMA_HOME": dir.path])
        #expect(cli.enrich(Machine(name: "default", status: .running), environment: ["COLIMA_HOME": dir.path]).dockerSocket == dir.appending(path: "default/docker.sock").path)
        #expect(cli.enrich(Machine(name: "default", status: .stopped), environment: ["COLIMA_HOME": dir.path]).dockerSocket == nil)
    }

    /// A failed create's hint names every flag, so running it makes the machine of the sheet (ux-r1-create-09).
    @Test func CASE_COLIMA_21_createHintNamesEveryFlag() {
        let args = ColimaStartFlags.arguments(for: MachineConfig(name: "work"))
        let hint = ColimaCLI.hintCommand(args, verb: "start")
        #expect(hint.hasPrefix("colima start --profile work --cpus "))
        #expect(hint.contains("--vm-type"))
        #expect(hint.hasSuffix("--activate=false"))
    }

    @Test func CASE_COLIMA_09_stopForce() async throws {
        let runner = ColimaScriptedRunner { _ in nil }
        let cli = ColimaCLI.scripted(runner)
        try await cli.stop("work", force: false) { _ in }
        try await cli.stop("work", force: true) { _ in }
        #expect(runner.recorded == [["stop", "--profile", "work"], ["stop", "--profile", "work", "--force"]])
    }

    @Test func CASE_COLIMA_10_restart() async throws {
        let runner = ColimaScriptedRunner { _ in nil }
        try await ColimaCLI.scripted(runner).restart("default", activate: false) { _ in }
        // Never `colima restart` (it would switch the context, D-018): stop, then start without activating.
        #expect(runner.recorded == [["stop", "--profile", "default"], ["start", "--profile", "default", "--activate=false", "--save-config=false"]])
    }

    /// The error of a failed command is the error only: it is not also a progress line, so cdesk does not print it twice (m3-rev-1-06).
    @Test func CASE_COLIMA_22_failureLineIsNotProgress() async throws {
        let runner = ColimaScriptedRunner { _ in
            (1, "", "time=\"t\" level=info msg=\"stopping colima\"\ntime=\"t\" level=fatal msg=\"error stopping vm: exit status 1\"")
        }
        let lines = Lines()
        await #expect(throws: DeskError.self) { try await ColimaCLI.scripted(runner).stop("work", force: false) { lines.add($0) } }
        #expect(lines.all.compactMap(ColimaOutputParser.logMessage) == ["stopping colima"])
    }

    /// The hint names the real command with the machine's profile, never a bare `colima start` (m3-rev-1-03).
    @Test func CASE_COLIMA_21_failureHintNamesTheProfile() async throws {
        let failing = ColimaScriptedRunner { _ in (1, "", "time=\"x\" level=fatal msg=\"boom\"") }
        let cli = ColimaCLI.scripted(failing)
        do { try await cli.stop("slow1", force: false) { _ in }; Issue.record("no error") } catch let e as DeskError {
            #expect(e.recovery == "Run colima stop --profile slow1 in a terminal for the full output")
        }
        do { try await cli.restart("work", activate: false) { _ in }; Issue.record("no error") } catch let e as DeskError {
            #expect(e.recovery == "Run colima stop --profile work in a terminal for the full output")
        }
        do { try await cli.start("work", activate: false) { _ in }; Issue.record("no error") } catch let e as DeskError {
            #expect(e.recovery == "Run colima start --profile work --activate=false in a terminal for the full output")
        }
        // the start step of a restart: stop works, start fails
        let startFails = ColimaScriptedRunner { args in args.first == "start" ? (1, "", "level=fatal msg=\"boom\"") : (0, "", "") }
        do { try await ColimaCLI.scripted(startFails).restart("work", activate: false) { _ in }; Issue.record("no error") } catch let e as DeskError {
            #expect(e.recovery == "Run colima start --profile work --activate=false in a terminal for the full output")
        }
    }

    @Test func CASE_COLIMA_11_createFlags() async throws {
        let runner = ColimaScriptedRunner { args in args.first == "list" ? (0, "", "") : nil }
        var config = MachineConfig(name: "dev", cpus: 4, memoryGiB: 8, diskGiB: 120, rootDiskGiB: 30, vmType: .vz, runtime: .docker, arch: .aarch64,
                                   kubernetes: true, kubernetesVersion: "v1.33.4+k3s1", vzRosetta: true,
                                   mounts: [MachineMount(location: "/work/code", writable: true), MachineMount(location: "/tmp/y")],
                                   mountType: .virtiofs, networkAddress: true, dns: ["1.1.1.1"], env: ["B": "2", "A": "1"], hostname: "dev",
                                   sshAgent: true, portForwarder: .ssh)
        try await ColimaCLI.scripted(runner).start(config: config) { _ in }
        let args = try #require(runner.recorded.last)
        #expect(args == ["start", "--profile", "dev", "--cpus", "4", "--memory", "8", "--disk", "120", "--root-disk", "30", "--vm-type", "vz",
                         "--runtime", "docker", "--arch", "aarch64", "--kubernetes=true", "--kubernetes-version", "v1.33.4+k3s1", "--vz-rosetta=true",
                         "--mount-type", "virtiofs", "--network-address=true", "--ssh-agent=true", "--port-forwarder", "ssh",
                         "--mount", "/work/code:w", "--mount", "/tmp/y", "--dns", "1.1.1.1", "--env", "A=1", "--env", "B=2",
                         "--hostname", "dev", "--activate=false"])
        config.activate = true
        config.memoryGiB = 1.5
        let activated = ColimaStartFlags.arguments(for: config)
        #expect(activated.last == "--activate=true")
        #expect(activated.contains("1.5"))
    }

    @Test func CASE_COLIMA_12_editStopsThenStarts() async throws {
        let home = try ColimaHome(profiles: ["default", "work"]); defer { home.cleanup() }
        let runner = ColimaScriptedRunner(reply: Self.runningList)
        let cli = ColimaCLI.scripted(runner, environment: home.environment)
        var config = try await cli.config("default")
        config.cpus = 6
        try await cli.start(config: config) { _ in }
        #expect(runner.recorded.map { $0.first } == ["list", "stop", "start"])
        #expect(runner.recorded[1] == ["stop", "--profile", "default"])
        let stopped = ColimaScriptedRunner(reply: Self.runningList)
        var work = try await ColimaCLI.scripted(stopped, environment: home.environment).config("work")
        work.cpus = 3
        try await ColimaCLI.scripted(stopped, environment: home.environment).start(config: work) { _ in }
        #expect(stopped.recorded.map { $0.first } == ["list", "start"])
    }

    /// Colima drops these fields on an existing machine and exits 0; the adapter refuses so "Edited" is never a lie (b-rev-1-03).
    @Test func CASE_COLIMA_12_editRefusesFieldsColimaCannotChange() async throws {
        let home = try ColimaHome(profiles: ["default"]); defer { home.cleanup() }
        let runner = ColimaScriptedRunner(reply: Self.runningList)
        let cli = ColimaCLI.scripted(runner, environment: home.environment)
        let current = try await cli.config("default")
        var changes: [MachineConfig] = []
        var c = current; c.arch = .x86_64; changes.append(c)
        c = current; c.vmType = .qemu; changes.append(c)
        c = current; c.runtime = .containerd; changes.append(c)
        c = current; c.mountType = .sshfs; changes.append(c)
        c = current; c.networkAddress = false; changes.append(c)
        c = current; c.diskGiB = current.diskGiB - 10; changes.append(c)
        for change in changes {
            await #expect(throws: DeskError.self) { try await cli.start(config: change) { _ in } }
        }
        #expect(!runner.recorded.contains { $0.first == "stop" || $0.first == "start" })
    }

    /// An empty list on edit must clear the old one: Colima keeps a list flag that is not passed (b-rev-1-04).
    @Test func CASE_COLIMA_12_editClearsEmptiedLists() async throws {
        let home = try ColimaHome(profiles: ["default"]); defer { home.cleanup() }
        let runner = ColimaScriptedRunner(reply: Self.runningList)
        let cli = ColimaCLI.scripted(runner, environment: home.environment)
        var config = try await cli.config("default")
        #expect(!config.mounts.isEmpty && !config.dns.isEmpty && !config.env.isEmpty && config.hostname != nil)
        config.mounts = []; config.dns = []; config.env = [:]; config.hostname = nil
        try await cli.start(config: config) { _ in }
        let args = try #require(runner.recorded.last)
        #expect(args.contains("--mount") && args.firstIndex(of: "--mount").map { args[$0 + 1] } == "none")
        #expect(args.contains("--dns=") && args.contains("--env=") && args.contains("--hostname="))
        // Create sends nothing for an empty list.
        let created = ColimaStartFlags.arguments(for: MachineConfig(name: "new"))
        #expect(!created.contains("none") && !created.contains("--dns=") && !created.contains("--env="))
    }

    @Test func CASE_COLIMA_13_deleteFlags() async throws {
        let runner = ColimaScriptedRunner { _ in nil }
        let cli = ColimaCLI.scripted(runner)
        try await cli.delete("work", withData: false) { _ in }
        try await cli.delete("work", withData: true) { _ in }
        #expect(runner.recorded == [["delete", "--profile", "work", "--force"], ["delete", "--profile", "work", "--force", "--data"]])
    }

    @Test func CASE_COLIMA_14_failureMessage() async throws {
        let runner = ColimaScriptedRunner { _ in (1, "", colimaGolden("start-fail.stderr")) }
        do {
            try await ColimaCLI.scripted(runner).start("work", activate: false) { _ in }
            Issue.record("expected a failure")
        } catch let error as DeskError {
            #expect(error.code == .commandFailed)
            #expect(error.message == "error starting vm: exit status 1")
        }
        let silent = ColimaScriptedRunner { _ in (3, "", "") }
        await #expect(throws: DeskError.self) { try await ColimaCLI.scripted(silent).restart("x", activate: false) { _ in } }
    }

    @Test func CASE_COLIMA_15_timeout() async throws {
        var timeouts = ColimaCLI.Timeouts()
        timeouts.query = .seconds(1)
        let runner = ColimaScriptedRunner(delay: .seconds(5)) { _ in nil }
        let cli = ColimaCLI(locate: { URL(filePath: "/x/colima") }, environment: [:], runner: runner, timeouts: timeouts)
        do {
            _ = try await cli.version()
            Issue.record("expected a timeout")
        } catch let error as DeskError {
            #expect(error.code == .timeout)
        }
    }

    @Test func CASE_COLIMA_16_usageParse() async throws {
        let runner = ColimaScriptedRunner { _ in (0, colimaGolden("usage.txt"), "") }
        let usage = try await ColimaCLI.scripted(runner).usage("default")
        #expect(runner.recorded[0].prefix(4) == ["ssh", "--profile", "default", "--"])
        #expect(usage.cpuPercent == 25)
        #expect(usage.memoryTotalBytes == 8_000_000 * 1024 && usage.memoryUsedBytes == 2_000_000 * 1024)
        #expect(usage.diskTotalBytes == 100_000_000_000 && usage.diskUsedBytes == 25_000_000_000)
        #expect(usage.uptimeSeconds == 3600)
    }

    /// Colima's folder: COLIMA_HOME, else ~/.colima, else the XDG one (b-rev-1-05).
    @Test func CASE_COLIMA_18_configFolderFollowsColima() throws {
        let root = FileManager.default.temporaryDirectory.appending(path: "dk-colima-xdg-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        let xdg = root.appending(path: ".config/colima")
        try FileManager.default.createDirectory(at: xdg, withIntermediateDirectories: true)
        let env = ["HOME": root.path(percentEncoded: false)]
        #expect(ColimaConfigFile.url(profile: "work", environment: env).path(percentEncoded: false) == xdg.path(percentEncoded: false) + "/work/colima.yaml")
        try FileManager.default.createDirectory(at: root.appending(path: ".colima"), withIntermediateDirectories: true)
        #expect(ColimaConfigFile.url(profile: "work", environment: env).path(percentEncoded: false).hasSuffix("/.colima/work/colima.yaml"))
    }

    /// `colima ssh` says `not running`, `colima status` says `is not running` (b-rev-1-06).
    @Test func CASE_COLIMA_17_usageStoppedRealSshText() async throws {
        let runner = ColimaScriptedRunner { _ in (1, "", "time=\"2026-01-01T10:00:00+07:00\" level=fatal msg=\"colima [profile=work] not running\"\n") }
        await #expect(throws: DeskError.machineNotRunning("work")) { try await ColimaCLI.scripted(runner).usage("work") }
    }

    /// The usage probe reads the data disk where Docker keeps its files, root only as a fallback (b-rev-1-07).
    @Test func CASE_COLIMA_16_usageProbesTheDataDisk() {
        #expect(VMUsageProbe.script.contains("df -P -B1 /var/lib/docker"))
    }

    @Test func CASE_COLIMA_17_usageStopped() async throws {
        let runner = ColimaScriptedRunner { _ in (1, "", colimaGolden("status-notrunning.stderr")) }
        await #expect(throws: DeskError.machineNotRunning("work")) { try await ColimaCLI.scripted(runner).usage("work") }
    }

    @Test func CASE_COLIMA_18_configRead() async throws {
        let config = ColimaConfigFile.parse(colimaGolden("colima.yaml"), name: "default")
        #expect(config.cpus == 4 && config.memoryGiB == 6 && config.diskGiB == 100 && config.rootDiskGiB == 20)
        #expect(config.vmType == .vz && config.runtime == .docker && config.arch == .host && config.mountType == .virtiofs)
        #expect(config.kubernetes && config.kubernetesVersion == "v1.33.4+k3s1")
        #expect(config.vzRosetta && config.sshAgent && config.networkAddress && config.hostname == "colima")
        #expect(config.dns == ["1.1.1.1", "8.8.8.8"])
        #expect(config.mounts == [MachineMount(location: "/Users/me/code", writable: true), MachineMount(location: "/tmp/colima", writable: false)])
        #expect(config.env == ["FOO": "bar", "EMPTY": ""])
        #expect(config.activate == false)
        // Through the adapter: COLIMA_HOME chooses the folder.
        let home = FileManager.default.temporaryDirectory.appending(path: "dk-colima-yaml-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: home.appending(path: "default"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: home) }
        try colimaGolden("colima.yaml").write(to: home.appending(path: "default/colima.yaml"), atomically: true, encoding: .utf8)
        let cli = ColimaCLI.scripted(ColimaScriptedRunner(reply: Self.runningList), environment: ["COLIMA_HOME": home.path(percentEncoded: false)])
        #expect(try await cli.config("default").cpus == 4)
        #expect(try await cli.list().first?.kubernetes == true)
        // No colima.yaml for a listed machine: refuse, never invent defaults that an edit would send as flags (b-rev-1-05).
        await #expect(throws: DeskError.self) { _ = try await cli.config("work") }
        await #expect(throws: DeskError.machineNotFound("ghost")) { try await cli.config("ghost") }
    }

    @Test func CASE_COLIMA_19_shellSession() async throws {
        // The PTY session around any program: /bin/sh stands for `colima ssh`.
        let session = try PTYSession(executable: URL(filePath: "/bin/sh"), arguments: ["-c", "read line; echo got:$line; exit 7"], environment: ["PATH": "/usr/bin:/bin"],
                                      size: TerminalSize(columns: 100, rows: 30))
        try await session.resize(TerminalSize(columns: 120, rows: 40))
        try await session.write(Array("hello\n".utf8))
        var text = ""
        for try await chunk in session.output { text += String(decoding: chunk, as: UTF8.self) }
        #expect(text.contains("got:hello"))
        #expect(await session.exitCode() == 7)
        await session.close()
    }
}

/// A thread-safe counter for the watch's callbacks.
final class LockIsolatedCount: @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0
    func add() { lock.lock(); count += 1; lock.unlock() }
    var value: Int { lock.lock(); defer { lock.unlock() }; return count }
}
