import AppKit
import CastleDesign
import DeskKit
import Foundation
import Observation

/// Where a terminal is in its life.
public enum TerminalState: Equatable, Sendable {
    case idle
    case connecting
    case connected
    case exited(Int32?)
    case failed(String)

    /// The status line under the screen; nil while nothing needs saying.
    public var statusText: String? {
        switch self {
        case .idle, .connected: nil
        case .connecting: "Connecting…"
        case .exited(let code): code.map { "Process exited with code \($0)." } ?? "Process exited."
        case .failed(let reason): "Could not open a shell: \(reason)"
        }
    }

    public var canReconnect: Bool {
        switch self {
        case .exited, .failed: true
        default: false
        }
    }
}

/// What the model needs from the drawn terminal (the AppKit view implements it; a test gives a fake).
@MainActor
public protocol TerminalScreen: AnyObject {
    var selectedText: String? { get }
    var bracketedPasteMode: Bool { get }
    func clearScreen()
}

/// The pasteboard, as two closures so a test does not touch the real one.
public struct TerminalClipboard: Sendable {
    public var read: @Sendable () -> String?
    public var write: @Sendable (String) -> Void
    public init(read: @escaping @Sendable () -> String?, write: @escaping @Sendable (String) -> Void) {
        self.read = read
        self.write = write
    }

    public static let general = TerminalClipboard(
        read: { NSPasteboard.general.string(forType: .string) },
        write: { NSPasteboard.general.clearContents(); NSPasteboard.general.setString($0, forType: .string) })
}

/// One terminal: opens a session through `open` once the view knows its size, moves output to the screen and keystrokes to the session.
/// Pages create it with `ExecClient` calls, for example `TerminalModel(title: name) { size in try await exec.container(machine, id, ["/bin/sh"], size) }`.
@MainActor @Observable
public final class TerminalModel {
    public typealias Opener = @Sendable (TerminalSize) async throws -> any TerminalSession

    public let title: String
    public private(set) var state: TerminalState = .idle
    public private(set) var lastSize = TerminalSize()
    public var settings: TerminalSettings
    /// Text copied lately ("Copied" shows for three seconds).
    public let copied = CopyConfirmation()

    /// The drawn screen takes output here. Output that arrived before it was set waits and is delivered first.
    @ObservationIgnored public var onOutput: (([UInt8]) -> Void)? {
        didSet { flushPending() }
    }
    /// Called before a new session starts, so the screen starts clean.
    @ObservationIgnored public var onNewSession: (() -> Void)?
    @ObservationIgnored public weak var screen: (any TerminalScreen)?

    @ObservationIgnored private let opener: Opener
    @ObservationIgnored private let clipboard: TerminalClipboard
    @ObservationIgnored private var session: (any TerminalSession)?
    @ObservationIgnored private var pump: Task<Void, Never>?
    @ObservationIgnored private var pending: [[UInt8]] = []
    @ObservationIgnored private var generation = 0

    public init(title: String, settings: TerminalSettings = TerminalSettings(), clipboard: TerminalClipboard = .general, open: @escaping Opener) {
        self.title = title
        self.settings = settings
        self.clipboard = clipboard
        self.opener = open
    }

    // MARK: Session

    /// Opens the session at `size`. Does nothing while a session is open or opening.
    public func connect(size: TerminalSize) {
        switch state {
        case .connecting, .connected: return
        default: break
        }
        lastSize = size
        state = .connecting
        generation += 1
        let mine = generation
        onNewSession?()
        pump = Task { [weak self, opener] in
            do {
                let session = try await opener(size)
                guard let self, self.generation == mine else { await session.close(); return }
                self.session = session
                self.state = .connected
                await self.consume(session, generation: mine)
            } catch {
                guard let self, self.generation == mine else { return }
                self.state = .failed(Self.words(error))
            }
        }
    }

    private func consume(_ session: any TerminalSession, generation mine: Int) async {
        do {
            for try await bytes in session.output {
                guard generation == mine else { return }
                deliver(bytes)
            }
            guard generation == mine else { return }
            let code = await session.exitCode()
            state = .exited(code)
        } catch {
            guard generation == mine else { return }
            state = .failed(Self.words(error))
        }
        self.session = nil
    }

    private static func words(_ error: any Error) -> String {
        (error as? DeskError)?.message ?? error.localizedDescription
    }

    private func deliver(_ bytes: [UInt8]) {
        if let onOutput { onOutput(bytes) } else { pending.append(bytes) }
    }

    private func flushPending() {
        guard let onOutput, !pending.isEmpty else { return }
        let waiting = pending
        pending = []
        waiting.forEach(onOutput)
    }

    /// Opens a fresh session at the last size (after the process ended or failed).
    public func reconnect() {
        guard state.canReconnect else { return }
        connect(size: lastSize)
    }

    /// Ends the session; no more output is delivered.
    public func close() {
        generation += 1
        pump?.cancel()
        pump = nil
        let ending = session
        session = nil
        if state == .connecting || state == .connected { state = .idle }
        if let ending { Task { await ending.close() } }
    }

    // MARK: Input

    public func send(_ bytes: [UInt8]) {
        guard let session, state == .connected else { return }
        Task { try? await session.write(bytes) }
    }

    /// The screen has a new grid. Sent to the session once per change; before the first connect it only remembers the size.
    public func resize(_ size: TerminalSize) {
        guard size != lastSize else { return }
        lastSize = size
        guard let session, state == .connected else { return }
        Task { try? await session.resize(size) }
    }

    // MARK: Clipboard

    /// Copies the selection. Returns false (and says nothing) when nothing is selected.
    @discardableResult
    public func copy() -> Bool {
        guard let text = screen?.selectedText, !text.isEmpty else { return false }
        return copied.run { clipboard.write(text); return true }
    }

    /// Sends the pasteboard text as typed input; wrapped in the bracketed-paste markers when the shell asked for them.
    @discardableResult
    public func paste() -> Bool {
        guard let text = clipboard.read(), !text.isEmpty else { return false }
        let body = text.replacingOccurrences(of: "\r\n", with: "\r").replacingOccurrences(of: "\n", with: "\r")
        if screen?.bracketedPasteMode == true {
            send(Array("\u{1b}[200~".utf8) + Array(body.utf8) + Array("\u{1b}[201~".utf8))
        } else {
            send(Array(body.utf8))
        }
        return true
    }

    /// Empties the screen and scrollback and asks the shell for a new prompt (Control-L).
    public func clear() {
        screen?.clearScreen()
        send([0x0c])
    }

    // MARK: Text size

    public func biggerText() { settings.bigger() }
    public func smallerText() { settings.smaller() }
    public func actualSize() { settings.resetFont() }
}

extension TerminalModel {
    /// Puts the model in a given state for pictures (the snapshot renderer cannot wait for a session).
    public func showForPicture(_ state: TerminalState) { self.state = state }
}
