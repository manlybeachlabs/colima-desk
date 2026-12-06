import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

@MainActor
struct LogsFeatureTests {
    func makeStore(lines: [LogLine] = [], stream: LogsFeature.State.StreamState = .streaming, configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<LogsFeature> {
        TestStore(initialState: LogsFeature.State(lines: lines, stream: stream)) { LogsFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            configure(&$0)
        }
    }

    @Test func S20_opensAndStreamsTail() async {
        let seen = LockIsolated<LogOptions?>(nil)
        let source = LogsSamples.lines(3)
        let store = TestStore(initialState: LogsFeature.State(machine: "default", containerID: "web")) { LogsFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.containersClient.logs = { _, _, options in
                seen.setValue(options)
                return AsyncThrowingStream { c in source.forEach { c.yield($0) }; c.finish() }
            }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.lines) { $0.stream = .streaming }
        await store.receive(\.streamEnded)
        #expect(store.state.lines.map(\.line) == source)
        #expect(seen.value?.tail == 500 && seen.value?.follow == true)
        #expect(store.state.isFollowing)
    }

    /// a-rev-2-02: leaving the tab and coming back starts the stream again, from the last line seen.
    @Test func S33_leaveAndReturnRestartsStream() async {
        let calls = LockIsolated<[LogOptions]>([])
        let first = LogsSamples.lines(3)
        let store = TestStore(initialState: LogsFeature.State(machine: "default", containerID: "web")) { LogsFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.containersClient.logs = { _, _, options in
                calls.withValue { $0.append(options) }
                return AsyncThrowingStream { c in if calls.value.count == 1 { first.forEach { c.yield($0) } } }
            }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.lines)
        await store.send(.onDisappear)
        #expect(store.state.stream == .connecting)
        await store.send(.onAppear)
        try? await Task.sleep(for: .milliseconds(50))
        #expect(calls.value.count == 2)
        #expect(calls.value.last?.tail == nil)
        #expect(calls.value.last?.since != nil || first.allSatisfy { $0.time == nil })
        #expect(store.state.lines.count == 3)
        await store.send(.onDisappear)
    }

    @Test func S21_followAppendsNewLines() async {
        let store = makeStore(lines: LogsSamples.lines(2))
        let more = LogsSamples.lines(5).suffix(3)
        await store.send(.lines(Array(more))) {
            $0.append(Array(more))
        }
        #expect(store.state.lines.count == 5)
        #expect(store.state.newLinesWhilePaused == 0)
    }

    @Test func S22_pauseCountsAndResumes() async {
        let store = makeStore(lines: LogsSamples.lines(2))
        await store.send(.pausePressed) { $0.isFollowing = false }
        let batch = LogsSamples.lines(3)
        await store.send(.lines(batch)) { $0.append(batch); }
        #expect(store.state.newLinesWhilePaused == 3)
        await store.send(.followPressed) { $0.isFollowing = true; $0.newLinesWhilePaused = 0 }
        await store.send(.pausePressed) { $0.isFollowing = false }
        await store.send(.userScrolledUp)
    }

    @Test func S23_searchCountsMatches() async {
        let store = makeStore(lines: LogsSamples.lines(30))
        store.exhaustivity = .off
        await store.send(.searchChanged("slow query"))
        #expect(store.state.matchIDs.count == 5)
        #expect(store.state.matchSummary == "5 of 5")
        await store.send(.searchChanged("SLOW"))
        #expect(store.state.matchIDs.count == 5)
        await store.send(.searchChanged(""))
        #expect(store.state.matchSummary == nil)
    }

    @Test func S24_nextPreviousWrap() async {
        let store = makeStore(lines: LogsSamples.lines(30))
        store.exhaustivity = .off
        await store.send(.searchChanged("slow query"))
        await store.send(.nextMatch)
        #expect(store.state.currentMatch == 0)
        await store.send(.previousMatch)
        #expect(store.state.currentMatch == 4)
        await store.send(.nextMatch)
        #expect(store.state.currentMatch == 0)
        #expect(store.state.currentMatchID == store.state.matchIDs[0])
    }

    @Test func S25_noMatches() async {
        let store = makeStore(lines: LogsSamples.lines(10))
        store.exhaustivity = .off
        await store.send(.searchChanged("zzz"))
        #expect(store.state.matchSummary == "No matches")
        await store.send(.nextMatch)
        #expect(store.state.currentMatch == nil)
    }

    @Test func S26_timestampsToggle() async {
        let store = makeStore(lines: [LogLine(time: LogsSamples.epoch, text: "hello")])
        #expect(store.state.exportText(selectionOnly: false).hasSuffix(" hello") && store.state.exportText(selectionOnly: false).count > 5)
        await store.send(.timestampsChanged(false)) { $0.showsTimestamps = false }
        #expect(store.state.exportText(selectionOnly: false) == "hello")
    }

    @Test func S27_stderrTag() async {
        let store = makeStore(lines: [LogLine(stream: .stderr, text: "boom")])
        #expect(store.state.exportText(selectionOnly: false) == "[stderr] boom")
    }

    @Test func S28_ansiStripAndRuns() async {
        #expect(AnsiText.strip("\u{1B}[32mOK\u{1B}[0m done") == "OK done")
        #expect(AnsiText.strip("plain") == "plain")
        #expect(AnsiText.strip("a\u{1B}]0;title\u{07}b") == "ab")
        let runs = AnsiText.runs("\u{1B}[31mred\u{1B}[0m plain \u{1B}[1;32mbold\u{1B}[0m")
        #expect(runs == [.init("red", colour: .red), .init(" plain "), .init("bold", colour: .green, bold: true)])
        let store = makeStore(lines: [LogLine(text: "\u{1B}[32mOK\u{1B}[0m")])
        #expect(store.state.exportText(selectionOnly: false) == "OK")
        await store.send(.coloursChanged(true)) { $0.rendersColours = true }
    }

    @Test func S29_copySelection() async {
        let copied = LockIsolated<String?>(nil)
        let store = makeStore(lines: LogsSamples.lines(5)) {
            $0.hostClient.copy = { copied.setValue($0) }
        }
        store.exhaustivity = .off
        await store.send(.selectionChanged([1, 2]))
        await store.send(.copyPressed) { $0.copied = true }
        await store.receive(\.copiedReset) { $0.copied = false }
        #expect(copied.value?.split(separator: "\n").count == 2)
        await store.send(.selectionChanged([]))
        await store.send(.copyPressed)
        await store.receive(\.copiedReset)
        #expect(copied.value?.split(separator: "\n").count == 5)
    }

    @Test func S30_saveToFile() async {
        let saved = LockIsolated<(String, String)?>(nil)
        let store = makeStore(lines: LogsSamples.lines(2)) {
            $0.logFileClient.save = { name, text in saved.setValue((name, text)); return name }
        }
        await store.send(.savePressed)
        await store.receive(\.saved) { $0.toast = "Saved shop-web-1.log" }
        #expect(saved.value?.0 == "shop-web-1.log")
        #expect(saved.value?.1.split(separator: "\n").count == 2)
        await store.send(.toastDismissed) { $0.toast = nil }

        let failing = makeStore(lines: LogsSamples.lines(1)) {
            $0.logFileClient.save = { _, _ in throw DeskError(.permissionDenied, "No permission") }
        }
        await failing.send(.savePressed)
        await failing.receive(\.saveFailed) { $0.toast = "Could not save: No permission" }
        let cancelled = makeStore(lines: LogsSamples.lines(1)) { $0.logFileClient.save = { _, _ in nil } }
        await cancelled.send(.savePressed)
        await cancelled.receive(\.saved)
    }

    @Test func S31_clear() async {
        let store = makeStore(lines: LogsSamples.lines(20))
        store.exhaustivity = .off
        await store.send(.searchChanged("slow"))
        await store.send(.clearPressed)
        #expect(store.state.lines.isEmpty && store.state.matchIDs.isEmpty && store.state.newLinesWhilePaused == 0)
        await store.send(.lines(LogsSamples.lines(1)))
        #expect(store.state.lines.count == 1)
    }

    @Test func S32_bufferCap() async {
        var state = LogsFeature.State(lines: LogsSamples.lines(12_500))
        #expect(state.lines.count == 10_000)
        #expect(state.droppedLines == 2_500)
        #expect(state.lines.first?.id == 2_500)
        state.selection = [0, 5_000]
        state.search = "slow"; state.recomputeMatches()
        state.append(LogsSamples.lines(1_500))
        #expect(state.lines.count == 10_000 && state.droppedLines == 4_000)
        #expect(state.matchIDs.allSatisfy { $0 >= state.lines[0].id })
        #expect(!state.selection.contains(0))
    }

    @Test func S33_endedFailedReconnect() async {
        let seen = LockIsolated<[LogOptions]>([])
        let store = makeStore(lines: LogsSamples.lines(3)) {
            $0.containersClient.logs = { _, _, o in seen.withValue { $0.append(o) }; return AsyncThrowingStream { $0.finish() } }
        }
        store.exhaustivity = .off
        await store.send(.streamEnded)
        #expect(store.state.stream == .ended)
        await store.send(.reconnect)
        await store.receive(\.streamEnded)
        #expect(seen.value.first?.tail == nil && seen.value.first?.since != nil)
        let err = DeskError(.dockerUnreachable, "gone")
        await store.send(.streamFailed(err))
        #expect(store.state.stream == .failed(err))
        let failing = makeStore(lines: []) { $0.containersClient.logs = { _, _, _ in AsyncThrowingStream { $0.finish(throwing: err) } } }
        failing.exhaustivity = .off
        await failing.send(.reconnect)
        await failing.receive(\.streamFailed)
        #expect(failing.state.stream == .failed(err))
    }

    @Test func S34_emptyState() async {
        let state = LogsFeature.State(machine: "default", containerID: "x")
        #expect(state.lines.isEmpty && state.stream == .connecting && state.matchSummary == nil)
    }

    @Test func S35_commands() async {
        #expect(LogsCommands.commands.map(\.id) == ["logs-find", "logs-next", "logs-previous", "logs-save", "logs-clear",
                                                    "logs-wrap", "logs-bigger", "logs-smaller", "logs-actual-size"])
        let store = makeStore()
        await store.send(.focusSearch) { $0.focusSearchTick = 1 }
    }

    /// C12: View > Wrap Log Lines turns wrapping off and on (the tab's Wrap switch too), View > Bigger / Smaller / Actual Log Text Size
    /// (⌘+ ⌘- ⌘0) step the text between 9 and 24 points; both are kept in the app's settings suite (a new Logs tab starts with them).
    @Test func S40_wrapAndTextSize() async {
        let defaults = UserDefaults(suiteName: NSTemporaryDirectory() + "logs-\(UUID().uuidString)")!
        // The state is made where the app makes it: inside the store's dependencies (the app root sets the settings suite).
        let store = withDependencies { $0.defaultAppStorage = defaults } operation: { makeStore { $0.defaultAppStorage = defaults } }
        #expect(store.state.wrapsLines && store.state.textSize == 12)
        await store.send(.wrapToggled) { $0.$wrapsLines.withLock { $0 = false } }
        await store.send(.textSizeChanged(.bigger)) { $0.$textSize.withLock { $0 = 13 } }
        await store.send(.textSizeChanged(.bigger)) { $0.$textSize.withLock { $0 = 14 } }
        await store.send(.textSizeChanged(.actual)) { $0.$textSize.withLock { $0 = 12 } }
        store.exhaustivity = .off(showSkippedAssertions: false)
        for _ in 0..<5 { await store.send(.textSizeChanged(.smaller)) }
        #expect(store.state.textSize == 9)
        #expect(defaults.bool(forKey: "logsWrapLines") == false)
        #expect(defaults.double(forKey: "logsTextSize") == 9)
        let menu = Set(LogsCommands.commands.filter { $0.menu == .view }.map { "\($0.title) \($0.key ?? "")" })
        #expect(menu == ["Wrap Log Lines ", "Bigger Log Text +", "Smaller Log Text -", "Actual Log Text Size 0"])
        await store.send(.wrapToggled) { $0.$wrapsLines.withLock { $0 = true } }
        await store.send(.textSizeChanged(.actual)) { $0.$textSize.withLock { $0 = 12 } }
    }
}
