// Copyright (c) 2026 Miro Hudak. MIT License. From colima-desktop (github.com/mx0r/colima-desktop), adapted for Colima Desk.
import ComposableArchitecture
import DeskKit
import Foundation

/// The Logs tab of a container: a bounded buffer of lines fed by `ContainersClient.logs`, follow / pause, search with next and previous,
/// timestamps and colour switches, copy, save and clear. Idea and buffer rules from colima-desktop's `LogsViewModel`.
@Reducer
public struct LogsFeature: Sendable {
    /// Lines kept; older ones drop off.
    public static let capacity = 10_000
    /// Lines asked for when the stream starts.
    public static let tailLines = 500
    static let flushInterval = Duration.milliseconds(100)
    /// The log text size (points): View > Bigger / Smaller / Actual Log Text Size (⌘+ ⌘- ⌘0), kept across launches.
    public static let defaultTextSize: Double = 12
    public static let textSizes: ClosedRange<Double> = 9...24

    public enum TextSizeStep: Equatable, Sendable { case bigger, smaller, actual }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var containerID: String
        public var containerName: String
        public var lines: [LogEntry] = []
        var nextID = 0
        public var stream: StreamState = .connecting
        public var isFollowing = true
        public var newLinesWhilePaused = 0
        public var droppedLines = 0
        public var showsTimestamps = true
        public var rendersColours = false
        /// View > Wrap Log Lines: long lines wrap (on) or run on with a sideways scroll (off). Kept across launches (the app's settings suite).
        @Shared(.appStorage("logsWrapLines")) public var wrapsLines = true
        @Shared(.appStorage("logsTextSize")) public var textSize = LogsFeature.defaultTextSize
        public var search = ""
        /// Ids of the lines that match `search`, oldest first.
        public var matchIDs: [Int] = []
        /// Index into `matchIDs` of the marked match.
        public var currentMatch: Int?
        public var selection: Set<Int> = []
        public var toast: String?
        public var copied = false
        public var focusSearchTick = 0
        /// A project's combined logs: the members read at once, each line prefixed with its service. Empty for one container.
        public var members: [LogMember] = []
        /// Only this service's lines (combined logs); nil shows every member.
        public var serviceFilter: String?

        public enum StreamState: Equatable, Sendable {
            case connecting
            case streaming
            case ended
            case failed(DeskError)
        }

        public init(machine: String, containerID: String, containerName: String? = nil) {
            self.machine = machine
            self.containerID = containerID
            self.containerName = containerName ?? containerID
        }

        /// A project's combined logs: `containerID` is the project name, the members stream together.
        public init(machine: String, project: String, members: [LogMember]) {
            self.init(machine: machine, containerID: project, containerName: project)
            self.members = members
        }

        public var isCombined: Bool { !members.isEmpty }

        /// The lines the view shows: every line, or one service's in combined logs.
        public var shownLines: [LogEntry] {
            guard let serviceFilter else { return lines }
            return lines.filter { $0.source == serviceFilter }
        }

        public var currentMatchID: Int? { currentMatch.flatMap { matchIDs.indices.contains($0) ? matchIDs[$0] : nil } }

        /// "3 of 12", "No matches" or nil when there is no search.
        public var matchSummary: String? {
            guard !search.isEmpty else { return nil }
            guard !matchIDs.isEmpty else { return "No matches" }
            return "\((currentMatch ?? 0) + 1) of \(matchIDs.count)"
        }

        /// The text of the lines (the selection, or every line when nothing is selected).
        public func exportText(selectionOnly: Bool) -> String {
            let shown = shownLines
            let chosen = selectionOnly && !selection.isEmpty ? shown.filter { selection.contains($0.id) } : shown
            return chosen.map { LogFormat.text($0.line, timestamps: showsTimestamps, source: $0.source) }.joined(separator: "\n")
        }

        mutating func append(_ batch: [LogLine]) {
            append(batch.map { (nil, $0) })
        }

        /// Appends lines of several members, oldest first (a line without a time keeps its place after the timed ones of the batch).
        mutating func append(sourced batch: [SourcedLogLine]) {
            let ordered = batch.enumerated().sorted { a, b in
                switch (a.element.line.time, b.element.line.time) {
                case let (ta?, tb?) where ta != tb: ta < tb
                default: a.offset < b.offset
                }
            }.map { ($0.element.source as String?, $0.element.line) }
            append(ordered)
        }

        private mutating func append(_ batch: [(String?, LogLine)]) {
            for (source, line) in batch {
                let entry = LogEntry(id: nextID, line: line, source: source)
                nextID += 1
                lines.append(entry)
                if !search.isEmpty, !LogFormat.ranges(of: search, in: AnsiText.strip(line.text)).isEmpty { matchIDs.append(entry.id) }
            }
            if lines.count > LogsFeature.capacity + LogsFeature.capacity / 10 { trim() }
            if !isFollowing { newLinesWhilePaused += batch.count }
        }

        mutating func trim() {
            let drop = lines.count - LogsFeature.capacity
            guard drop > 0 else { return }
            lines.removeFirst(drop)
            droppedLines += drop
            let first = lines[0].id
            let removed = matchIDs.prefix { $0 < first }.count
            matchIDs.removeFirst(removed)
            if let current = currentMatch { currentMatch = matchIDs.isEmpty ? nil : max(0, min(current - removed, matchIDs.count - 1)) }
            selection = selection.filter { $0 >= first }
        }

        mutating func recomputeMatches() {
            matchIDs = search.isEmpty ? [] : lines.filter { !LogFormat.ranges(of: search, in: AnsiText.strip($0.line.text)).isEmpty }.map(\.id)
            currentMatch = matchIDs.isEmpty ? nil : matchIDs.count - 1
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case lines([LogLine])
        /// Combined logs: lines of several members.
        case sourcedLines([SourcedLogLine])
        /// Combined logs: show one service only (nil: all).
        case serviceFilterChanged(String?)
        case streamEnded
        case streamFailed(DeskError)
        case reconnect
        case followPressed
        case pausePressed
        case userScrolledUp
        case searchChanged(String)
        case nextMatch
        case previousMatch
        case focusSearch
        case timestampsChanged(Bool)
        case coloursChanged(Bool)
        /// View > Wrap Log Lines and the tab's Wrap switch.
        case wrapToggled
        /// View > Bigger, Smaller, Actual Log Text Size.
        case textSizeChanged(TextSizeStep)
        case selectionChanged(Set<Int>)
        case copyPressed
        case copiedReset
        case savePressed
        case saved(String?)
        case saveFailed(String)
        case clearPressed
        case toastDismissed
    }

    enum CancelID { case stream, copied }

    @Dependency(\.containersClient) var containers
    @Dependency(\.hostClient) var host
    @Dependency(\.logFileClient) var files
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                // First open, or coming back after the tab was left: start again from the last line seen.
                guard state.stream == .connecting else { return .none }
                return stream(state, Self.resumeOptions(state))

            case .onDisappear:
                // The stream is cancelled; say so, so that coming back restarts it.
                if state.stream == .streaming { state.stream = .connecting }
                return .cancel(id: CancelID.stream)

            case let .lines(batch):
                state.stream = .streaming
                state.append(batch)
                return .none

            case let .sourcedLines(batch):
                state.stream = .streaming
                state.append(sourced: batch)
                return .none

            case let .serviceFilterChanged(service):
                state.serviceFilter = service
                state.selection = []
                return .none

            case .streamEnded:
                state.stream = .ended
                return .none

            case let .streamFailed(error):
                state.stream = .failed(error)
                return .none

            case .reconnect:
                state.stream = .connecting
                return stream(state, Self.resumeOptions(state))

            case .followPressed:
                state.isFollowing = true
                state.newLinesWhilePaused = 0
                return .none

            case .pausePressed, .userScrolledUp:
                state.isFollowing = false
                return .none

            case let .searchChanged(text):
                state.search = text
                state.recomputeMatches()
                state.isFollowing = state.search.isEmpty ? state.isFollowing : false
                return .none

            case .nextMatch:
                guard !state.matchIDs.isEmpty else { return .none }
                state.currentMatch = ((state.currentMatch ?? -1) + 1) % state.matchIDs.count
                state.isFollowing = false
                return .none

            case .previousMatch:
                guard !state.matchIDs.isEmpty else { return .none }
                let current = state.currentMatch ?? 0
                state.currentMatch = (current - 1 + state.matchIDs.count) % state.matchIDs.count
                state.isFollowing = false
                return .none

            case .focusSearch:
                state.focusSearchTick += 1
                return .none

            case let .timestampsChanged(on):
                state.showsTimestamps = on
                return .none

            case .wrapToggled:
                state.$wrapsLines.withLock { $0.toggle() }
                return .none

            case let .textSizeChanged(step):
                let range = LogsFeature.textSizes
                state.$textSize.withLock { size in
                    switch step {
                    case .bigger: size = min(range.upperBound, size + 1)
                    case .smaller: size = max(range.lowerBound, size - 1)
                    case .actual: size = LogsFeature.defaultTextSize
                    }
                }
                return .none

            case let .coloursChanged(on):
                state.rendersColours = on
                return .none

            case let .selectionChanged(ids):
                state.selection = ids
                return .none

            case .copyPressed:
                let text = state.exportText(selectionOnly: true)
                guard !text.isEmpty else { return .none }
                state.copied = true
                return .merge(
                    .run { _ in await host.copy(text) },
                    .run { send in
                        try await clock.sleep(for: .seconds(3))
                        await send(.copiedReset)
                    }.cancellable(id: CancelID.copied, cancelInFlight: true)
                )

            case .copiedReset:
                state.copied = false
                return .none

            case .savePressed:
                let text = state.exportText(selectionOnly: false) + "\n"
                let name = "\(state.containerName).log"
                return .run { send in
                    do { await send(.saved(try await files.save(name, text))) } catch { await send(.saveFailed(DeskError.wrap(error).message)) }
                }

            case let .saved(name):
                if let name { state.toast = "Saved \(name)" }
                return .none

            case let .saveFailed(message):
                state.toast = "Could not save: \(message)"
                return .none

            case .clearPressed:
                state.lines = []
                state.matchIDs = []
                state.currentMatch = nil
                state.selection = []
                state.newLinesWhilePaused = 0
                state.droppedLines = 0
                return .none

            case .toastDismissed:
                state.toast = nil
                return .none
            }
        }
    }

    /// Fresh options with no lines yet; otherwise from just after the last line that has a time.
    static func resumeOptions(_ state: State) -> LogOptions {
        let last = state.lines.last { $0.line.time != nil }?.line.time
        return last.map { LogOptions(tail: nil, follow: true, since: $0.addingTimeInterval(0.001), timestamps: true) }
            ?? LogOptions(tail: tailLines, follow: true, timestamps: true)
    }

    /// Streams lines into `.lines` batches every 100 ms; finishes with `.streamEnded` or `.streamFailed`.
    private func stream(_ state: State, _ options: LogOptions) -> Effect<Action> {
        if state.isCombined { return combinedStream(state, options) }
        let machine = state.machine, id = state.containerID
        return .run { send in
            let pending = LockIsolated<[LogLine]>([])
            let outcome = LockIsolated<Result<Void, any Error>?>(nil)
            let reader = Task {
                do {
                    for try await line in containers.logs(machine, id, options) { pending.withValue { $0.append(line) } }
                    outcome.setValue(.success(()))
                } catch is CancellationError {
                } catch {
                    outcome.setValue(.failure(error))
                }
            }
            await withTaskCancellationHandler {
                while !Task.isCancelled {
                    try? await clock.sleep(for: Self.flushInterval)
                    let batch = pending.withValue { lines -> [LogLine] in defer { lines = [] }; return lines }
                    if !batch.isEmpty { await send(.lines(batch)) }
                    if let result = outcome.value {
                        let rest = pending.withValue { lines -> [LogLine] in defer { lines = [] }; return lines }
                        if !rest.isEmpty { await send(.lines(rest)) }
                        switch result {
                        case .success: await send(.streamEnded)
                        case let .failure(error): await send(.streamFailed(DeskError.wrap(error)))
                        }
                        return
                    }
                }
            } onCancel: { reader.cancel() }
        }
        .cancellable(id: CancelID.stream, cancelInFlight: true)
    }

    /// Combined logs: one reader per member, merged into `.sourcedLines` batches every 100 ms (each batch in time order). Ends when every
    /// member's stream ended; a member that fails ends the whole stream with its error.
    private func combinedStream(_ state: State, _ options: LogOptions) -> Effect<Action> {
        let machine = state.machine, members = state.members
        return .run { send in
            let pending = LockIsolated<[SourcedLogLine]>([])
            let finished = LockIsolated(0)
            let failure = LockIsolated<(any Error)?>(nil)
            let readers = members.map { member in
                Task {
                    do {
                        for try await line in containers.logs(machine, member.id, options) {
                            pending.withValue { $0.append(SourcedLogLine(source: member.name, line: line)) }
                        }
                    } catch is CancellationError {
                    } catch {
                        failure.setValue(error)
                    }
                    finished.withValue { $0 += 1 }
                }
            }
            await withTaskCancellationHandler {
                while !Task.isCancelled {
                    try? await clock.sleep(for: Self.flushInterval)
                    let batch = pending.withValue { lines -> [SourcedLogLine] in defer { lines = [] }; return lines }
                    if !batch.isEmpty { await send(.sourcedLines(batch)) }
                    if let error = failure.value {
                        await send(.streamFailed(DeskError.wrap(error)))
                        readers.forEach { $0.cancel() }
                        return
                    }
                    if finished.value == members.count {
                        let rest = pending.withValue { lines -> [SourcedLogLine] in defer { lines = [] }; return lines }
                        if !rest.isEmpty { await send(.sourcedLines(rest)) }
                        await send(.streamEnded)
                        return
                    }
                }
            } onCancel: { readers.forEach { $0.cancel() } }
        }
        .cancellable(id: CancelID.stream, cancelInFlight: true)
    }
}
