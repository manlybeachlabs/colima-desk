import DeskKit
import Foundation
import Testing
@testable import DeskTerminal

@MainActor
final class FakeScreen: TerminalScreen {
    var selectedText: String?
    var bracketedPasteMode = false
    var cleared = 0
    func clearScreen() { cleared += 1 }
}

final class Box<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: T
    init(_ value: T) { self.value = value }
    func get() -> T { lock.withLock { value } }
    func set(_ v: T) { lock.withLock { value = v } }
}

final class Clip: @unchecked Sendable {
    private let lock = NSLock()
    var text: String?
    var client: TerminalClipboard {
        TerminalClipboard(read: { [self] in lock.withLock { text } }, write: { [self] in let t = $0; lock.withLock { text = t } })
    }
}

@MainActor
func wait(_ what: @autoclosure () -> Bool, _ message: Comment = "timeout") async {
    for _ in 0 ..< 400 where !what() { try? await Task.sleep(for: .milliseconds(5)) }
    #expect(what(), message)
}

@MainActor
func makeModel(sessions: Box<[ScriptedTerminalSession]> = Box([]), sizes: Box<[TerminalSize]> = Box([]), clipboard: Clip = Clip(), fail: String? = nil) -> TerminalModel {
    TerminalModel(title: "web-1", clipboard: clipboard.client) { size in
        sizes.set(sizes.get() + [size])
        if let fail { throw DeskError(.invalidInput, fail) }
        let s = ScriptedTerminalSession()
        sessions.set(sessions.get() + [s])
        return s
    }
}

@MainActor
struct TerminalModelTests {
    @Test func S01_opensWithSize() async {
        let sizes = Box<[TerminalSize]>([])
        let model = makeModel(sizes: sizes)
        #expect(model.state == .idle)
        let text = Box("")
        model.onOutput = { text.set(text.get() + String(decoding: $0, as: UTF8.self)) }
        model.connect(size: TerminalSize(columns: 100, rows: 30))
        #expect(model.state == .connecting)
        await wait(model.state == .connected)
        await wait(text.get().contains("colima:~$ "))
        #expect(sizes.get() == [TerminalSize(columns: 100, rows: 30)])
        #expect(text.get().contains("Welcome to Ubuntu"))
    }

    @Test func S02_outputInOrder() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        let text = Box("")
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        // output sent before the screen is attached waits and arrives first
        sessions.get()[0].emit("one ")
        sessions.get()[0].emit("two ")
        try? await Task.sleep(for: .milliseconds(50))
        model.onOutput = { text.set(text.get() + String(decoding: $0, as: UTF8.self)) }
        sessions.get()[0].emit("three")
        await wait(text.get().hasSuffix("one two three"))
        #expect(model.state.statusText == nil)
    }

    @Test func S03_keystrokesSent() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        let text = Box("")
        model.onOutput = { text.set(text.get() + String(decoding: $0, as: UTF8.self)) }
        model.send(Array("ignored".utf8))   // not connected yet
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        model.send(Array("ls\r".utf8))
        await wait(sessions.get()[0].written == Array("ls\r".utf8))
        await wait(text.get().contains("ls\r\n"))
    }

    @Test func S04_resizeOncePerChange() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        model.connect(size: TerminalSize(columns: 80, rows: 24))
        await wait(model.state == .connected)
        model.resize(TerminalSize(columns: 80, rows: 24))
        model.resize(TerminalSize(columns: 120, rows: 24))
        model.resize(TerminalSize(columns: 120, rows: 24))
        await wait(sessions.get()[0].sizes.count == 1)
        try? await Task.sleep(for: .milliseconds(30))
        #expect(sessions.get()[0].sizes == [TerminalSize(columns: 120, rows: 24)])
    }

    @Test func S05_exitShowsCode() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        model.onOutput = { _ in }
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        model.send(Array("exit\r".utf8))
        await wait(model.state == .exited(0))
        #expect(model.state.statusText == "Process exited with code 0.")
        #expect(model.state.canReconnect)
        #expect(TerminalState.exited(nil).statusText == "Process exited.")
    }

    @Test func S06_openFails() async {
        let model = makeModel(fail: "Container web-1 is not running")
        model.connect(size: TerminalSize())
        await wait(model.state == .failed("Container web-1 is not running"))
        #expect(model.state.statusText == "Could not open a shell: Container web-1 is not running")
        #expect(model.state.canReconnect)
    }

    @Test func S07_reconnect() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let sizes = Box<[TerminalSize]>([])
        let model = makeModel(sessions: sessions, sizes: sizes)
        let fresh = Box(0)
        model.onNewSession = { fresh.set(fresh.get() + 1) }
        model.onOutput = { _ in }
        model.reconnect()                       // nothing to reconnect yet
        #expect(model.state == .idle)
        model.connect(size: TerminalSize(columns: 90, rows: 20))
        await wait(model.state == .connected)
        model.send(Array("exit\r".utf8))
        await wait(model.state.canReconnect)
        model.reconnect()
        await wait(sessions.get().count == 2 && model.state == .connected)
        #expect(sizes.get() == [TerminalSize(columns: 90, rows: 20), TerminalSize(columns: 90, rows: 20)])
        #expect(fresh.get() == 2)
    }

    @Test func S13_copy() async {
        let clip = Clip()
        let model = makeModel(clipboard: clip)
        let screen = FakeScreen()
        model.screen = screen
        #expect(!model.copy())                  // nothing selected: nothing happens
        #expect(!model.copied.isCopied)
        screen.selectedText = "docker ps"
        #expect(model.copy())
        #expect(clip.text == "docker ps")
        #expect(model.copied.isCopied)
    }

    @Test func S14_paste() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let clip = Clip()
        let model = makeModel(sessions: sessions, clipboard: clip)
        let screen = FakeScreen()
        model.screen = screen
        model.onOutput = { _ in }
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        #expect(!model.paste())                 // empty pasteboard
        clip.text = "echo a\necho b"
        #expect(model.paste())
        await wait(sessions.get()[0].written == Array("echo a\recho b".utf8))
        screen.bracketedPasteMode = true
        clip.text = "x"
        #expect(model.paste())
        let bracketed = Array("echo a\recho b".utf8) + Array("\u{1b}[200~x\u{1b}[201~".utf8)
        await wait(sessions.get()[0].written == bracketed)
    }

    @Test func S16_clear() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        let screen = FakeScreen()
        model.screen = screen
        model.onOutput = { _ in }
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        model.clear()
        #expect(screen.cleared == 1)
        await wait(sessions.get()[0].written == [0x0c])
    }

    @Test func S17_closeOnLeave() async {
        let sessions = Box<[ScriptedTerminalSession]>([])
        let model = makeModel(sessions: sessions)
        let text = Box("")
        model.onOutput = { text.set(text.get() + String(decoding: $0, as: UTF8.self)) }
        model.connect(size: TerminalSize())
        await wait(model.state == .connected)
        model.close()
        await wait(sessions.get()[0].isClosed)
        let before = text.get()
        sessions.get()[0].emit("late")
        try? await Task.sleep(for: .milliseconds(50))
        #expect(text.get() == before)
        #expect(model.state == .idle)
    }
}

struct TerminalSettingsTests {
    @Test func S08_bigger() {
        var s = TerminalSettings()
        #expect(s.fontSize == 13)
        s.bigger()
        #expect(s.fontSize == 14)
    }

    @Test func S09_smallerClamps() {
        var s = TerminalSettings(fontSize: 9)
        #expect(!s.canShrink)
        s.smaller()
        #expect(s.fontSize == 9)
        var big = TerminalSettings(fontSize: 32)
        big.bigger()
        #expect(big.fontSize == 32 && !big.canGrow)
        #expect(TerminalSettings(fontSize: 2).fontSize == 9)
    }

    @Test @MainActor func S10_reset() {
        let model = makeModel()
        model.settings = TerminalSettings(fontSize: 18)
        model.actualSize()
        #expect(model.settings.fontSize == 13)
        model.biggerText(); model.biggerText(); model.smallerText()
        #expect(model.settings.fontSize == 14)
    }

    @Test func S15_scrollback() {
        #expect(TerminalSettings().scrollback == 10_000)
        #expect(TerminalSettings(scrollback: 5).scrollback == 500)
        #expect(TerminalSettings(scrollback: 9_999_999).scrollback == 100_000)
    }
}
