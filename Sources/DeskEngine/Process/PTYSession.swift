import DeskKit
import Foundation
import Synchronization

/// A process in a pseudo terminal as a DeskKit `TerminalSession` (used by `colima ssh`, later by exec).
/// The child is a session leader whose controlling terminal is the pty slave; the session owns the master side.
public final class PTYSession: TerminalSession, Sendable {
    private struct State {
        var exitCode: Int32?
        var closed = false
    }

    private let master: Int32
    private let pid: pid_t
    private final class Box: Sendable { let state = Mutex(State()) }
    private let box = Box()
    public let output: AsyncThrowingStream<[UInt8], any Error>

    /// Starts `executable` with `arguments` in a new pty of `size`.
    public init(executable: URL, arguments: [String], environment: [String: String], size: TerminalSize) throws {
        var masterFD: Int32 = -1
        var slaveFD: Int32 = -1
        var window = winsize(ws_row: UInt16(clamping: size.rows), ws_col: UInt16(clamping: size.columns), ws_xpixel: 0, ws_ypixel: 0)
        guard openpty(&masterFD, &slaveFD, nil, nil, &window) == 0 else {
            throw DeskError(.commandFailed, "Could not open a terminal", recovery: nil)
        }
        var slaveName = [CChar](repeating: 0, count: 128)
        ptsname_r(masterFD, &slaveName, slaveName.count)
        Foundation.close(slaveFD)  // the child opens the slave by name: that makes it the controlling terminal of its new session

        var actions: posix_spawn_file_actions_t?
        posix_spawn_file_actions_init(&actions)
        defer { posix_spawn_file_actions_destroy(&actions) }
        posix_spawn_file_actions_addopen(&actions, 0, slaveName, O_RDWR, 0)
        posix_spawn_file_actions_adddup2(&actions, 0, 1)
        posix_spawn_file_actions_adddup2(&actions, 0, 2)
        var attributes: posix_spawnattr_t?
        posix_spawnattr_init(&attributes)
        defer { posix_spawnattr_destroy(&attributes) }
        posix_spawnattr_setflags(&attributes, Int16(POSIX_SPAWN_SETSID))

        let argv = ([executable.path(percentEncoded: false)] + arguments).map { strdup($0) } + [nil]
        let envp = environment.map { strdup("\($0.key)=\($0.value)") } + [nil]
        defer { argv.forEach { free($0) }; envp.forEach { free($0) } }
        var childPID: pid_t = 0
        let status = posix_spawn(&childPID, executable.path(percentEncoded: false), &actions, &attributes, argv, envp)
        guard status == 0 else {
            Foundation.close(masterFD)
            throw DeskError(.commandFailed, "Could not start \(executable.lastPathComponent)", recovery: nil)
        }
        master = masterFD
        pid = childPID

        let (stream, continuation) = AsyncThrowingStream<[UInt8], any Error>.makeStream()
        output = stream
        let fd = masterFD
        let process = childPID
        let box = self.box
        let reader = Thread {
            var buffer = [UInt8](repeating: 0, count: 8192)
            while true {
                let count = read(fd, &buffer, buffer.count)
                if count > 0 { continuation.yield(Array(buffer[0..<count])) } else if count < 0 && errno == EINTR { continue } else { break }
            }
            var raw: Int32 = 0
            waitpid(process, &raw, 0)
            // WIFEXITED: low 7 bits zero; else signal number.
            let code: Int32 = (raw & 0x7f) == 0 ? (raw >> 8) & 0xff : 128 + (raw & 0x7f)
            box.state.withLock { $0.exitCode = code }
            continuation.finish()
        }
        reader.name = "pty-reader"
        reader.start()
    }

    public func write(_ bytes: [UInt8]) async throws {
        var offset = 0
        while offset < bytes.count {
            let written = bytes[offset...].withUnsafeBytes { Foundation.write(master, $0.baseAddress, $0.count) }
            if written < 0 {
                if errno == EINTR { continue }
                throw DeskError(.commandFailed, "The terminal is closed")
            }
            offset += written
        }
    }

    public func resize(_ size: TerminalSize) async throws {
        var window = winsize(ws_row: UInt16(clamping: size.rows), ws_col: UInt16(clamping: size.columns), ws_xpixel: 0, ws_ypixel: 0)
        _ = ioctl(master, TIOCSWINSZ, &window)
        kill(pid, SIGWINCH)
    }

    public func exitCode() async -> Int32? { box.state.withLock { $0.exitCode } }

    public func close() async {
        let first = box.state.withLock { state -> Bool in
            defer { state.closed = true }
            return !state.closed
        }
        guard first else { return }
        if box.state.withLock({ $0.exitCode }) == nil { kill(pid, SIGHUP) }
        Foundation.close(master)
    }
}
