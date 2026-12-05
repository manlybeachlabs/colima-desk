import Darwin
import DeskKit
import Foundation

/// One line a command printed.
public struct KubeOutputLine: Equatable, Sendable {
    public var stream: LogLine.Stream
    public var text: String
    public init(stream: LogLine.Stream, text: String) {
        self.stream = stream
        self.text = text
    }
}

/// A command that was started and may still run.
public protocol KubeRunningCommand: Sendable {
    /// Lines of stdout and stderr; finishes when the command ended and both pipes are closed.
    var output: AsyncStream<KubeOutputLine> { get }
    /// The exit status once it ended.
    func wait() async -> Int32
    func terminate()
}

public struct KubeCommandResult: Equatable, Sendable {
    public var status: Int32
    public var stdout: String
    public var stderr: String
    public init(status: Int32, stdout: String, stderr: String) {
        self.status = status
        self.stdout = stdout
        self.stderr = stderr
    }
}

/// How the adapter starts programs (replaced by a scripted runner in unit tests).
public protocol KubeCommandRunner: Sendable {
    func run(_ executable: String, _ arguments: [String], environment: [String: String]) async throws -> KubeCommandResult
    func start(_ executable: String, _ arguments: [String], environment: [String: String]) throws -> any KubeRunningCommand
}

extension KubeCommandRunner {
    public func run(_ executable: String, _ arguments: [String], environment: [String: String]) async throws -> KubeCommandResult {
        let command = try start(executable, arguments, environment: environment)
        var out: [String] = []
        var err: [String] = []
        for await line in command.output {
            if line.stream == .stdout { out.append(line.text) } else { err.append(line.text) }
        }
        let status = await command.wait()
        return KubeCommandResult(status: status, stdout: out.joined(separator: "\n"), stderr: err.joined(separator: "\n"))
    }
}

/// Foundation.Process behind the runner protocol.
public struct SystemKubeRunner: KubeCommandRunner {
    public init() {}

    public func start(_ executable: String, _ arguments: [String], environment: [String: String]) throws -> any KubeRunningCommand {
        try SystemRunningCommand(executable, arguments, environment)
    }
}

final class SystemRunningCommand: KubeRunningCommand, @unchecked Sendable {
    let output: AsyncStream<KubeOutputLine>
    private let process = Process()
    private let lock = NSLock()
    private var buffers: [LogLine.Stream: Data] = [.stdout: Data(), .stderr: Data()]
    private var open = 2
    private var continuation: AsyncStream<KubeOutputLine>.Continuation!

    init(_ executable: String, _ arguments: [String], _ environment: [String: String]) throws {
        var holder: AsyncStream<KubeOutputLine>.Continuation!
        output = AsyncStream(bufferingPolicy: .unbounded) { holder = $0 }
        continuation = holder
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        process.environment = environment
        process.standardInput = FileHandle.nullDevice
        let stdout = Pipe(), stderr = Pipe()
        process.standardOutput = stdout
        process.standardError = stderr
        for (pipe, stream) in [(stdout, LogLine.Stream.stdout), (stderr, .stderr)] {
            pipe.fileHandleForReading.readabilityHandler = { [self] handle in
                let data = handle.availableData
                if data.isEmpty {
                    handle.readabilityHandler = nil
                    finish(stream)
                } else {
                    feed(data, stream)
                }
            }
        }
        do {
            try process.run()
        } catch {
            stdout.fileHandleForReading.readabilityHandler = nil
            stderr.fileHandleForReading.readabilityHandler = nil
            continuation.finish()
            throw DeskError(.commandFailed, "Could not start \(executable)", recovery: error.localizedDescription)
        }
    }

    private func feed(_ data: Data, _ stream: LogLine.Stream) {
        lock.lock()
        defer { lock.unlock() }
        buffers[stream, default: Data()].append(data)
        while let newline = buffers[stream]?.firstIndex(of: 0x0A), let buffer = buffers[stream] {
            let line = buffer[buffer.startIndex..<newline]
            continuation.yield(KubeOutputLine(stream: stream, text: String(decoding: line, as: UTF8.self)))
            buffers[stream] = Data(buffer[buffer.index(after: newline)...])
        }
    }

    private func finish(_ stream: LogLine.Stream) {
        lock.lock()
        defer { lock.unlock() }
        if let rest = buffers[stream], !rest.isEmpty {
            continuation.yield(KubeOutputLine(stream: stream, text: String(decoding: rest, as: UTF8.self)))
            buffers[stream] = Data()
        }
        open -= 1
        if open == 0 { continuation.finish() }
    }

    func wait() async -> Int32 {
        await withCheckedContinuation { (resume: CheckedContinuation<Int32, Never>) in
            DispatchQueue.global().async { [process] in
                process.waitUntilExit()
                resume.resume(returning: process.terminationStatus)
            }
        }
    }

    func terminate() {
        if process.isRunning { process.terminate() }
    }
}

/// A free TCP port on localhost (bind to port 0 and read it back).
func freeLocalPort() throws -> Int {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    guard fd >= 0 else { throw DeskError(.commandFailed, "No free local port") }
    defer { close(fd) }
    var address = sockaddr_in()
    address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    address.sin_family = sa_family_t(AF_INET)
    address.sin_addr.s_addr = inet_addr("127.0.0.1")
    address.sin_port = 0
    let bound = withUnsafePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
    }
    guard bound == 0 else { throw DeskError(.commandFailed, "No free local port") }
    var length = socklen_t(MemoryLayout<sockaddr_in>.size)
    let named = withUnsafeMutablePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(fd, $0, &length) }
    }
    guard named == 0 else { throw DeskError(.commandFailed, "No free local port") }
    return Int(UInt16(bigEndian: address.sin_port))
}
