// Copyright (c) 2026 Miro Hudak. MIT License. Structure adapted from colima-desktop (ColimaCLIClient) for Colima Desk.
import DeskKit
import Foundation

/// The `colima` CLI adapter (ColimaPort). `COLIMA_HOME` in the environment chooses the state folder.
public struct ColimaCLI: ColimaPort {
    /// Time limits per kind of command.
    public struct Timeouts: Sendable {
        public var query: Duration = .seconds(20)
        public var probe: Duration = .seconds(10)
        /// Start, stop, restart, delete: a first start downloads an image.
        public var operation: Duration = .seconds(30 * 60)
        public init() {}
    }

    private let locate: @Sendable () async -> URL?
    private let environment: [String: String]
    private let runner: any ProcessRunning
    private let timeouts: Timeouts

    /// - Parameters:
    ///   - locate: finds the executable on each call (the settings path may change); nil → "Colima is not installed".
    ///   - environment: the host environment; PATH gets the Homebrew folders and the executable's folder.
    public init(locate: @escaping @Sendable () async -> URL?, environment: [String: String] = ProcessInfo.processInfo.environment,
                runner: any ProcessRunning = FoundationProcessRunner(), timeouts: Timeouts = Timeouts()) {
        self.locate = locate
        self.environment = environment
        self.runner = runner
        self.timeouts = timeouts
    }

    /// Finds colima by `override` (the settings path), then `COLIMA_PATH` of the environment (dev and test runs), then PATH, then the Homebrew folders.
    public init(override: String? = nil, environment: [String: String] = ProcessInfo.processInfo.environment,
                runner: any ProcessRunning = FoundationProcessRunner(), timeouts: Timeouts = Timeouts()) {
        let locator = ExecutableLocator(pathVariable: environment["PATH"] ?? "", useDefaultFolders: !ColimaPathLocator.noDefaultColima(environment))
        self.init(locate: { locator.locateColima(override: override ?? environment["COLIMA_PATH"]) }, environment: environment, runner: runner, timeouts: timeouts)
    }

    // MARK: Reading

    public func list() async throws -> [Machine] {
        let result = try await run(["list", "--json"], timeout: timeouts.query)
        try check(result, "list", arguments: ["list", "--json"])
        let home = (await childEnvironment())
        return try ColimaOutputParser.parseList(result.stdoutText).map { enrich($0, environment: home) }
    }

    public func status(_ name: String) async throws -> Machine {
        let listed = try await list().first { $0.name == name }
        let result = try await run(["status", "--profile", name, "--json"], timeout: timeouts.query)
        if result.exitCode != 0, ColimaOutputParser.isNotRunning(stderr: result.stderrText) {
            guard let listed else { throw DeskError.machineNotFound(name) }
            var stopped = listed
            if stopped.status == .running { stopped.status = .stopped }
            return stopped
        }
        try check(result, "status")
        return try ColimaOutputParser.parseStatus(result.stdoutText, name: name, base: listed)
    }

    public func config(_ name: String) async throws -> MachineConfig {
        let url = ColimaConfigFile.url(profile: name, environment: await childEnvironment())
        guard let text = try? String(contentsOf: url, encoding: .utf8) else {
            guard try await list().contains(where: { $0.name == name }) else { throw DeskError.machineNotFound(name) }
            throw DeskError(.commandFailed, "The configuration of machine \(name) was not found",
                            recovery: "Start the machine once from a terminal, then try again")
        }
        return ColimaConfigFile.parse(text, name: name)
    }

    public func version() async throws -> String {
        let result = try await run(["version"], timeout: timeouts.query)
        try check(result, "version")
        guard let version = ColimaOutputParser.parseVersion(result.stdoutText) else {
            throw DeskError(.commandFailed, "Colima printed an unknown version", recovery: "Update Colima and try again")
        }
        return version
    }

    public func usage(_ name: String) async throws -> VMUsage {
        let result = try await run(["ssh", "--profile", name, "--", "sh", "-c", VMUsageProbe.script], timeout: timeouts.probe)
        if result.exitCode != 0, ColimaOutputParser.isNotRunning(stderr: result.stderrText) { throw DeskError.machineNotRunning(name) }
        try check(result, "ssh")
        return try VMUsageProbe.parse(result.stdoutText)
    }

    // MARK: Control

    public func start(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws {
        // --activate=false: starting a machine never switches the person's Docker or kube context (D-018), unless it is the machine the person
        // chose for docker commands (T7: Colima removed its context at the stop; --activate=true makes it current again).
        // --save-config=false: it also must not write `autoActivate` into the person's colima.yaml (`--save-config` defaults to true).
        try await control(["start", "--profile", name, "--activate=\(activate)", "--save-config=false"], verb: "start", progress: progress)
    }

    /// Create, or edit: a running machine is stopped first, then started with every field as a flag.
    public func start(config: MachineConfig, progress: @escaping ProgressLine) async throws {
        var current: MachineConfig?
        if let existing = try await list().first(where: { $0.name == config.name }) {
            current = try await self.config(config.name)
            if let current, let refusal = ColimaStartFlags.fixedFieldChange(from: current, to: config) { throw refusal }
            if existing.status == .running { try await stop(config.name, force: false, progress: progress) }
        }
        try await control(ColimaStartFlags.arguments(for: config, replacing: current), verb: "start", progress: progress)
    }

    public func stop(_ name: String, force: Bool, progress: @escaping ProgressLine) async throws {
        try await control(["stop", "--profile", name] + (force ? ["--force"] : []), verb: "stop", progress: progress)
    }

    public func restart(_ name: String, activate: Bool, progress: @escaping ProgressLine) async throws {
        // Not `colima restart`: it has no --activate flag and would switch the context (D-018). Stop, then start from the saved config;
        // the chosen machine activates (T7).
        try await control(["stop", "--profile", name], verb: "restart", progress: progress)
        try await control(["start", "--profile", name, "--activate=\(activate)", "--save-config=false"], verb: "restart", progress: progress)
    }

    public func delete(_ name: String, withData: Bool, progress: @escaping ProgressLine) async throws {
        try await control(["delete", "--profile", name, "--force"] + (withData ? ["--data"] : []), verb: "delete", progress: progress)
    }

    public func shell(_ name: String, size: TerminalSize) async throws -> any TerminalSession {
        guard let executable = await locate() else { throw DeskError.colimaNotInstalled }
        if let machine = try await list().first(where: { $0.name == name }) {
            guard machine.status == .running else { throw DeskError.machineNotRunning(name) }
        } else {
            throw DeskError.machineNotFound(name)
        }
        return try PTYSession(executable: executable, arguments: ["ssh", "--profile", name], environment: await childEnvironment(), size: size)
    }

    // MARK: Plumbing

    private func control(_ arguments: [String], verb: String, progress: @escaping ProgressLine) async throws {
        let result = try await run(arguments, timeout: timeouts.operation) { line in
            // Colima's line as printed (with its `context=`): the operation queue reads the step from it (ux-r1-create-03).
            if !ColimaOutputParser.isFailureLine(line), ColimaOutputParser.logMessage(line) != nil { progress(line) }
        }
        try check(result, verb, arguments: arguments)
    }

    private func childEnvironment() async -> [String: String] {
        ChildEnvironment.make(base: environment, executable: await locate(), colimaHome: nil, limaHome: nil)
    }

    private func run(_ arguments: [String], timeout: Duration, onStderrLine: (@Sendable (String) -> Void)? = nil) async throws -> ProcessResult {
        guard let executable = await locate() else { throw DeskError.colimaNotInstalled }
        do {
            return try await runner.run(executable: executable, arguments: arguments, environment: await childEnvironment(), timeout: timeout,
                                        onStderrLine: onStderrLine)
        } catch ProcessRunnerError.timedOut {
            throw DeskError(.timeout, "colima \(arguments.first ?? "") took too long", recovery: "Try again")
        } catch let error as CocoaError where error.code == .fileNoSuchFile || error.code == .fileReadNoPermission {
            throw DeskError.colimaNotInstalled
        }
    }

    private func check(_ result: ProcessResult, _ verb: String, arguments: [String] = []) throws {
        guard result.exitCode != 0 else { return }
        let message = ColimaOutputParser.errorMessage(fromStderr: result.stderrText)
        throw DeskError(.commandFailed, message.isEmpty ? "colima \(verb) failed (exit \(result.exitCode))" : message,
                        recovery: "Run \(Self.hintCommand(arguments, verb: verb)) in a terminal for the full output")
    }

    /// The command to run by hand, with the machine's `--profile` (a bare `colima start` would act on `default` and switch the Docker context).
    /// A plain start names the profile and `--activate=false`; a create or edit names every flag, so running it makes the machine with the
    /// settings chosen in the sheet, not Colima's defaults (ux-r1-create-09).
    static func hintCommand(_ arguments: [String], verb: String) -> String {
        guard let command = arguments.first else { return "colima \(verb)" }
        let plain: Set<String> = ["--activate=false", "--save-config=false"]
        if command == "start", arguments.dropFirst().contains(where: { $0.hasPrefix("-") && $0 != "--profile" && !plain.contains($0) }) {
            return (["colima"] + arguments.filter { $0 != "--save-config=false" }).map(shellQuoted).joined(separator: " ")
        }
        var parts = ["colima", command]
        if let flag = arguments.firstIndex(of: "--profile"), arguments.indices.contains(flag + 1) { parts += ["--profile", arguments[flag + 1]] }
        if command == "start" { parts.append("--activate=false") }
        return parts.joined(separator: " ")
    }

    static func shellQuoted(_ word: String) -> String {
        let safe = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_=./:,@%+"))
        if !word.isEmpty, word.unicodeScalars.allSatisfy(safe.contains) { return word }
        return "'" + word.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    /// Fills VM type, mount type and Kubernetes from the profile's colima.yaml when the list does not carry them.
    /// The Docker socket of a running machine from its profile folder when the list does not carry it (`colima status` is read later):
    /// right after Colima's done the detail showed "Not available" for 5 s on the real tools.
    func enrich(_ machine: Machine, environment: [String: String]) -> Machine {
        var machine = machine
        if machine.dockerSocket == nil, machine.status == .running {
            let socket = URL(filePath: ColimaConfigFile.stateFolder(environment: environment)).appending(path: machine.name).appending(path: "docker.sock").path
            if FileManager.default.fileExists(atPath: socket) { machine.dockerSocket = socket }
        }
        let url = ColimaConfigFile.url(profile: machine.name, environment: environment)
        guard let text = try? String(contentsOf: url, encoding: .utf8) else { return machine }
        let config = ColimaConfigFile.parse(text, name: machine.name)
        var enriched = machine
        enriched.vmType = config.vmType
        enriched.mountType = config.mountType
        enriched.kubernetes = config.kubernetes
        return enriched
    }
}
