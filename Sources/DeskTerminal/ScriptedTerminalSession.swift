import DeskKit
import Foundation

/// A terminal session that needs no process: prints a banner, echoes input, understands `exit` and `seq N`. For previews, snapshots and tests.
/// It records what it was sent (`written`) and the sizes it was told (`sizes`).
public final class ScriptedTerminalSession: TerminalSession, @unchecked Sendable {
    public let output: AsyncThrowingStream<[UInt8], any Error>
    private let continuation: AsyncThrowingStream<[UInt8], any Error>.Continuation
    private let lock = NSLock()
    private var code: Int32?
    private var closed = false
    private var line = ""
    private var _written: [UInt8] = []
    private var _sizes: [TerminalSize] = []
    private let prompt: String

    public init(banner: String = "Welcome to Ubuntu 24.04.3 LTS (colima default)", prompt: String = "colima:~$ ") {
        (output, continuation) = AsyncThrowingStream<[UInt8], any Error>.makeStream()
        self.prompt = prompt
        continuation.yield(Array("\(banner)\r\n\(prompt)".utf8))
    }

    public var written: [UInt8] { lock.withLock { _written } }
    public var sizes: [TerminalSize] { lock.withLock { _sizes } }
    public var isClosed: Bool { lock.withLock { closed } }

    /// Sends output as if the process printed it.
    public func emit(_ text: String) { continuation.yield(Array(text.utf8)) }
    /// Ends the output with an error, as a broken connection does.
    public func fail(_ error: any Error) { continuation.finish(throwing: error) }

    public func write(_ bytes: [UInt8]) async throws {
        if lock.withLock({ code != nil }) { throw DeskError(.commandFailed, "The terminal has ended") }
        lock.withLock { _written += bytes }
        for byte in bytes {
            if byte == 13 || byte == 10 {
                let typed = lock.withLock { () -> String in defer { line = "" }; return line }
                continuation.yield(Array("\r\n".utf8))
                run(typed.trimmingCharacters(in: .whitespaces))
            } else {
                lock.withLock { line.append(Character(UnicodeScalar(byte))) }
                continuation.yield([byte])
            }
        }
    }

    private func run(_ command: String) {
        if command == "exit" {
            lock.withLock { code = 0 }
            continuation.yield(Array("logout\r\n".utf8))
            continuation.finish()
            return
        }
        if command.hasPrefix("seq "), let n = Int(command.dropFirst(4)), n > 0 {
            continuation.yield(Array((1 ... n).map { "\($0)\r\n" }.joined().utf8))
        }
        continuation.yield(Array(prompt.utf8))
    }

    public func resize(_ size: TerminalSize) async throws { lock.withLock { _sizes.append(size) } }

    public func exitCode() async -> Int32? { lock.withLock { code } }

    public func close() async {
        lock.withLock { closed = true; if code == nil { code = 0 } }
        continuation.finish()
    }
}
