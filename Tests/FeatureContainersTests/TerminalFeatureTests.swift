import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

final class ScriptedSession: TerminalSession, @unchecked Sendable {
    let output: AsyncThrowingStream<[UInt8], any Error>
    let continuation: AsyncThrowingStream<[UInt8], any Error>.Continuation
    let written = LockIsolated<[UInt8]>([])
    let code = LockIsolated<Int32?>(nil)
    init() { (output, continuation) = AsyncThrowingStream<[UInt8], any Error>.makeStream() }
    func write(_ bytes: [UInt8]) async throws { written.withValue { $0 += bytes } }
    func resize(_ size: TerminalSize) async throws {}
    func exitCode() async -> Int32? { code.value }
    func close() async { continuation.finish() }
}

@MainActor
struct TerminalFeatureTests {
    func store(session: @escaping @Sendable () -> ScriptedSession, command: LockIsolated<[[String]]> = .init([]), clock: any Clock<Duration> = ImmediateClock(),
               configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<TerminalFeature> {
        let s = TestStore(initialState: TerminalFeature.State(machine: "default", containerID: "web")) { TerminalFeature() } withDependencies: {
            $0.continuousClock = clock
            $0.uuid = .incrementing
            $0.terminalSessions = TerminalSessions()
            $0.execClient.container = { _, _, cmd, _ in command.withValue { $0.append(cmd) }; return session() }
            configure(&$0)
        }
        s.exhaustivity = .off
        return s
    }

    @Test func S36_opensWithSh() async {
        let commands = LockIsolated<[[String]]>([])
        let session = ScriptedSession()
        let store = store(session: { session }, command: commands)
        await store.send(.onAppear)
        await store.receive(\.opened)
        session.continuation.yield(Array("/ # ".utf8))
        await store.receive(\.output)
        #expect(store.state.status == .connected)
        #expect(commands.value == [["/bin/sh"]])
        #expect(store.state.transcript.text == "/ # ")
        await store.send(.onDisappear)
    }

    @Test func S37_typingWrites() async {
        let session = ScriptedSession()
        let store = store(session: { session })
        await store.send(.onAppear)
        await store.receive(\.opened)
        await store.send(.input("ls\r"))
        await store.send(.paste("echo hi"))
        await store.send(.interruptPressed)
        try? await Task.sleep(for: .milliseconds(50))
        #expect(String(decoding: session.written.value, as: UTF8.self) == "ls\recho hi\u{3}")
        await store.send(.onDisappear)
    }

    @Test func S38_shellPickerReopens() async {
        let commands = LockIsolated<[[String]]>([])
        let store = store(session: { ScriptedSession() }, command: commands)
        await store.send(.onAppear)
        await store.receive(\.opened)
        await store.send(.shellChanged(.bash))
        await store.receive(\.opened)
        #expect(commands.value == [["/bin/sh"], ["/bin/bash"]])
        #expect(store.state.shell == .bash && store.state.status == .connected)
        await store.send(.onDisappear)
    }

    @Test func S39_endedAndReconnect() async {
        // Clean exit: ended with a Reconnect button, no automatic wait.
        let first = ScriptedSession()
        let store = store(session: { first })
        await store.send(.onAppear)
        await store.receive(\.opened)
        first.code.setValue(0)
        first.continuation.finish()
        await store.receive(\.ended)
        #expect(store.state.status == .ended(exitCode: 0))

        // Cut off (exit 137): waits, then reconnects when the container runs again.
        let sessions = LockIsolated<[ScriptedSession]>([ScriptedSession(), ScriptedSession()])
        let index = LockIsolated(0)
        let restart = self.store(session: { sessions.withValue { s in defer { index.withValue { $0 += 1 } }; return s[min(index.value, 1)] } }) {
            $0.containersClient.inspect = { _, _ in
                ContainerDetails(container: Container(id: "web", name: "web", image: "nginx", state: .running, status: "Up", created: Date()))
            }
        }
        await restart.send(.onAppear)
        await restart.receive(\.opened)
        sessions.value[0].code.setValue(137)
        sessions.value[0].continuation.finish()
        await restart.receive(\.ended)
        await restart.receive(\.containerRunningAgain)
        await restart.receive(\.opened)
        #expect(restart.state.status == .connected)
        #expect(restart.state.transcript.text.contains("reconnecting"))
        await restart.send(.onDisappear)

        // Not running: failed, with Try Again.
        let notRunning = self.store(session: { ScriptedSession() }) {
            $0.execClient.container = { _, _, _, _ in throw DeskError(.invalidInput, "Container web is not running", recovery: "Start it first") }
        }
        await notRunning.send(.onAppear)
        await notRunning.receive(\.failed)
        #expect(notRunning.state.status == .failed(DeskError(.invalidInput, "Container web is not running", recovery: "Start it first")))

        // Copy.
        let copied = LockIsolated<String?>(nil)
        let copy = self.store(session: { ScriptedSession() }) { $0.hostClient.copy = { copied.setValue($0) } }
        await copy.send(.output(Array("hello\r\nworld".utf8)))
        await copy.send(.copyPressed)
        await copy.receive(\.copiedReset)
        #expect(copied.value == "hello\nworld")
        var transcript = TerminalTranscript()
        transcript.feed(Array("abc\u{8}\u{8}X\r\nok\u{1B}[0m\u{1B}[3".utf8))
        transcript.feed(Array("2m!".utf8))
        #expect(transcript.text == "aXc\nok!")
    }
}
