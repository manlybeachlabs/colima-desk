import DeskKit
import Darwin
import Foundation

/// Reads whether this Mac can give a new machine the Krunkit engine (D-039): Apple silicon, macOS 14 or later, Colima 0.10 or later,
/// `limactl info` listing `krunkit` in `vmTypes`, and the `krunkit` program (found by the same PATH rules as colima). The first missing
/// piece is the answer. Never throws: anything unreadable counts as missing.
public struct EngineCapabilityProbe: Sendable {
    /// The Mac itself.
    public struct Host: Equatable, Sendable {
        public var appleSilicon: Bool
        public var macOSMajor: Int
        public init(appleSilicon: Bool, macOSMajor: Int) {
            self.appleSilicon = appleSilicon
            self.macOSMajor = macOSMajor
        }

        /// The real Mac; on a private run (fakes, tests) `FAKE_HOST_ARCH` (`arm64`, `x86_64`) and `FAKE_HOST_MACOS` (e.g. `13`) stand in.
        public static func current(environment: [String: String]) -> Host {
            var host = Host(appleSilicon: Self.isAppleSilicon(), macOSMajor: ProcessInfo.processInfo.operatingSystemVersion.majorVersion)
            guard PrivateRun.isPrivate(environment) else { return host }
            if let arch = environment["FAKE_HOST_ARCH"], !arch.isEmpty { host.appleSilicon = arch == "arm64" || arch == "aarch64" }
            if let major = environment["FAKE_HOST_MACOS"].flatMap({ Int($0.split(separator: ".").first ?? "") }) { host.macOSMajor = major }
            return host
        }

        /// Apple silicon, also when this process runs under Rosetta.
        static func isAppleSilicon() -> Bool {
            var value: Int32 = 0
            var size = MemoryLayout<Int32>.size
            return sysctlbyname("hw.optional.arm64", &value, &size, nil, 0) == 0 && value == 1
        }
    }

    public static let minimumMacOS = 14
    public static let minimumColima = (0, 10)

    private let environment: [String: String]
    private let runner: any ProcessRunning
    private let host: @Sendable () -> Host
    private let colimaExecutable: @Sendable () async -> URL?
    private let colimaVersion: @Sendable () async -> String?

    public init(environment: [String: String] = ProcessInfo.processInfo.environment, runner: any ProcessRunning = FoundationProcessRunner(),
                host: (@Sendable () -> Host)? = nil, colimaExecutable: @escaping @Sendable () async -> URL?,
                colimaVersion: @escaping @Sendable () async -> String?) {
        self.environment = environment
        self.runner = runner
        let env = environment
        self.host = host ?? { Host.current(environment: env) }
        self.colimaExecutable = colimaExecutable
        self.colimaVersion = colimaVersion
    }

    public func detect() async -> EngineCapability {
        let host = host()
        let locator = await self.locator()
        let brew = brewPath(locator)
        func missing(_ piece: EngineCapability.Missing) -> EngineCapability {
            EngineCapability(missing: piece, rosetta: host.appleSilicon, brewPath: brew)
        }
        guard host.appleSilicon else { return missing(.appleSilicon) }
        guard host.macOSMajor >= Self.minimumMacOS else { return missing(.macOS) }
        guard let version = await colimaVersion(), Self.atLeast(version, Self.minimumColima) else { return missing(.colima) }
        guard let limactl = locator.locate("limactl", override: nil),
              let info = try? await runner.run(executable: limactl, arguments: ["info"], environment: await childEnvironment(), timeout: .seconds(15), onStderrLine: nil),
              info.exitCode == 0, Self.vmTypes(fromLimaInfo: info.stdoutText).contains("krunkit") else { return missing(.limaDriver) }
        guard let krunkit = locator.locate("krunkit", override: nil) else { return missing(.krunkit) }
        let printed = try? await runner.run(executable: krunkit, arguments: ["--version"], environment: await childEnvironment(), timeout: .seconds(10), onStderrLine: nil)
        guard let printed, printed.exitCode == 0 else { return missing(.krunkit) }
        return EngineCapability(missing: nil, krunkitVersion: Self.version(in: printed.stdoutText + printed.stderrText), rosetta: true, brewPath: brew)
    }

    /// Homebrew's `brew`; a private run with `FAKE_BREW=missing` has none (the fakes' no-Homebrew Mac).
    func brewPath(_ locator: ExecutableLocator) -> String? {
        if PrivateRun.isPrivate(environment), environment["FAKE_BREW"] == "missing" { return nil }
        return locator.locate("brew", override: nil)?.path(percentEncoded: false)
    }

    /// The Mac itself (or the private run's stand-in).
    public func currentHost() -> Host { host() }

    /// The PATH rules of colima: PATH, the colima program's own folder, and the Homebrew folders unless the run pins Colima (fakes, tests).
    /// A private run with `DESK_TOOLS_DIR` looks only there (the fakes' bin folder), so a fake run never finds a real brew, docker or krunkit.
    func locator() async -> ExecutableLocator {
        if PrivateRun.isPrivate(environment), let dir = environment["DESK_TOOLS_DIR"], !dir.isEmpty {
            return ExecutableLocator(pathVariable: dir, useDefaultFolders: false)
        }
        var path = environment["PATH"] ?? ""
        if let colima = await colimaExecutable() { path = colima.deletingLastPathComponent().path(percentEncoded: false) + ":" + path }
        return ExecutableLocator(pathVariable: path, useDefaultFolders: !ColimaPathLocator.noDefaultColima(environment))
    }

    public func childEnvironment() async -> [String: String] {
        ChildEnvironment.make(base: environment, executable: await colimaExecutable(), colimaHome: nil, limaHome: nil)
    }

    /// `vmTypes` of `limactl info` (JSON).
    public static func vmTypes(fromLimaInfo text: String) -> [String] {
        guard let data = text.data(using: .utf8), let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        return object["vmTypes"] as? [String] ?? []
    }

    /// The first dotted number in a line, e.g. `1.3.2` of `krunkit 1.3.2`.
    public static func version(in text: String) -> String? {
        for word in text.split(whereSeparator: { $0 == " " || $0 == "\n" || $0 == "\t" }) {
            let trimmed = word.trimmingCharacters(in: CharacterSet(charactersIn: "v,"))
            if trimmed.first?.isNumber == true, trimmed.contains(".") { return trimmed }
        }
        return nil
    }

    /// `0.10.3` is at least (0, 10).
    public static func atLeast(_ version: String, _ minimum: (Int, Int)) -> Bool {
        let parts = version.trimmingCharacters(in: CharacterSet(charactersIn: "v")).split(separator: ".").map { Int($0.prefix { $0.isNumber }) ?? 0 }
        let major = parts.first ?? 0, minor = parts.count > 1 ? parts[1] : 0
        return major != minimum.0 ? major > minimum.0 : minor >= minimum.1
    }
}

/// Install Krunkit: `brew install krunkit`, only when pressed (the D-039 API; `HomebrewInstaller` does the work).
public enum KrunkitInstaller {
    public static func run(brew: URL, environment: [String: String]) -> AsyncThrowingStream<String, any Error> {
        HomebrewInstaller.run(brew: brew, formula: "krunkit", environment: environment)
    }

    typealias LineBuffer = HomebrewInstaller.LineBuffer
}

/// `brew install <formula>` for one formula (D-040: one formula per call, so the failed tool is known), only when the person pressed Install.
/// Never `upgrade`, `reinstall` or `uninstall`. Its output lines (stdout and stderr) as they come; throws a DeskError naming the formula and
/// Homebrew's last line when brew fails. Ending the stream (Cancel) terminates this brew by its own process.
public enum HomebrewInstaller {
    public static func run(brew: URL, formula: String, environment: [String: String]) -> AsyncThrowingStream<String, any Error> {
        AsyncThrowingStream { continuation in
            let process = Process()
            process.executableURL = brew
            process.arguments = ["install", formula]
            var env = environment
            env["HOMEBREW_NO_AUTO_UPDATE"] = env["HOMEBREW_NO_AUTO_UPDATE"] ?? "1"
            env["HOMEBREW_NO_ENV_HINTS"] = "1"
            env["HOMEBREW_NO_COLOR"] = "1"
            // Never upgrade what is already installed (a dependency's upgrade included).
            env["HOMEBREW_NO_INSTALL_UPGRADE"] = "1"
            process.environment = env
            let pipe = Pipe()
            process.standardOutput = pipe
            process.standardError = pipe
            process.standardInput = FileHandle.nullDevice
            let buffer = LineBuffer()
            let last = LastLine()
            pipe.fileHandleForReading.readabilityHandler = { handle in
                let data = handle.availableData
                if data.isEmpty { handle.readabilityHandler = nil; return }
                for line in buffer.append(data) { last.set(line); continuation.yield(line) }
            }
            process.terminationHandler = { process in
                pipe.fileHandleForReading.readabilityHandler = nil
                let rest = pipe.fileHandleForReading.readDataToEndOfFile()
                for line in buffer.append(rest) + buffer.flush() { last.set(line); continuation.yield(line) }
                if process.terminationStatus == 0 { continuation.finish() }
                else {
                    let line = last.get().map { " (\($0))" } ?? ""
                    continuation.finish(throwing: DeskError(.commandFailed, "brew install \(formula) failed\(line)",
                                                            recovery: "Run brew install \(formula) in Terminal for the full output"))
                }
            }
            continuation.onTermination = { _ in if process.isRunning { process.terminate() } }
            do { try process.run() } catch {
                continuation.finish(throwing: DeskError(.commandFailed, "Homebrew could not be started", recovery: "Run brew install \(formula) in Terminal"))
            }
        }
    }

    /// The last output line (the failure's words).
    final class LastLine: @unchecked Sendable {
        private let lock = NSLock()
        private var line: String?
        func set(_ text: String) { lock.lock(); line = text; lock.unlock() }
        func get() -> String? { lock.lock(); defer { lock.unlock() }; return line }
    }

    /// Splits output into lines across reads.
    final class LineBuffer: @unchecked Sendable {
        private let lock = NSLock()
        private var pending = Data()
        func append(_ data: Data) -> [String] {
            lock.lock(); defer { lock.unlock() }
            pending.append(data)
            var lines: [String] = []
            while let newline = pending.firstIndex(where: { $0 == 0x0A || $0 == 0x0D }) {
                let line = String(decoding: pending[pending.startIndex..<newline], as: UTF8.self)
                pending.removeSubrange(pending.startIndex...newline)
                if !line.trimmingCharacters(in: .whitespaces).isEmpty { lines.append(line) }
            }
            return lines
        }
        func flush() -> [String] {
            lock.lock(); defer { lock.unlock() }
            let line = String(decoding: pending, as: UTF8.self)
            pending = Data()
            return line.trimmingCharacters(in: .whitespaces).isEmpty ? [] : [line]
        }
    }
}
