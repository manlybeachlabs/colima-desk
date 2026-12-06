import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Logs tab. Rows are drawn lazily (only the rows in view exist); search is a bar over the list.
public struct LogsView: View {
    @Bindable var store: StoreOf<LogsFeature>
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @FocusState private var searchFocused: Bool
    @State private var atBottom = true
    @State private var listWidth: CGFloat = 0

    public init(store: StoreOf<LogsFeature>) { self.store = store }

    public var body: some View {
        VStack(spacing: 0) {
            toolbar
            Divider().overlay(p.sep)
            content
            footer
        }
        .background(p.page)
        .toast(store.toast)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("logs-root")
        .onAppear { store.send(.onAppear) }
        .onDisappear { store.send(.onDisappear) }
        .onChange(of: store.focusSearchTick) { searchFocused = true }
        .task(id: store.toast) {
            guard store.toast != nil else { return }
            try? await Task.sleep(for: .seconds(3))
            store.send(.toastDismissed)
        }
    }

    // MARK: Toolbar

    /// The full bar when it fits, else the same buttons as icons with help tags (a label never breaks inside a word).
    private var toolbar: some View {
        ViewThatFits(in: .horizontal) {
            toolbar(compact: false)
            toolbar(compact: true)
        }
    }

    @ViewBuilder private func toolLabel(_ title: String, _ symbol: String, compact: Bool) -> some View {
        if compact { Image(systemName: symbol).accessibilityLabel(title) } else { Label(title, systemImage: symbol).lineLimit(1).fixedSize() }
    }

    private func toolbar(compact: Bool) -> some View {
        HStack(spacing: CastleSpace.s) {
            CastleField("Search", label: "Search logs", text: $store.search.sending(\.searchChanged))
                .frame(minWidth: 120, maxWidth: 240)
                .focused($searchFocused)
                .onSubmit { store.send(.nextMatch) }
                .accessibilityIdentifier("logs-search")
            if let summary = store.matchSummary {
                Text(summary).font(.castle(.caption)).foregroundStyle(store.matchIDs.isEmpty ? p.orangeInk : p.text2).lineLimit(1).fixedSize()
                    .accessibilityIdentifier("logs-search-summary")
            }
            Button { store.send(.previousMatch) } label: { Image(systemName: "chevron.up") }
                .buttonStyle(.castle(.secondary, size: .controlIcon)).disabled(store.matchIDs.isEmpty)
                .keyboardShortcut("g", modifiers: [.command, .shift]).help("Previous match")
                .accessibilityLabel("Previous match").accessibilityIdentifier("logs-previous")
            Button { store.send(.nextMatch) } label: { Image(systemName: "chevron.down") }
                .buttonStyle(.castle(.secondary, size: .controlIcon)).disabled(store.matchIDs.isEmpty)
                .keyboardShortcut("g", modifiers: .command).help("Next match")
                .accessibilityLabel("Next match").accessibilityIdentifier("logs-next")
            Spacer(minLength: CastleSpace.s)
            if store.isCombined { serviceMenu }
            switchButton("Time", on: store.showsTimestamps, id: "logs-timestamps", compact: compact) { store.send(.timestampsChanged(!store.showsTimestamps)) }
            switchButton("Colours", on: store.rendersColours, id: "logs-colours", compact: compact) { store.send(.coloursChanged(!store.rendersColours)) }
            switchButton("Wrap", on: store.wrapsLines, id: "logs-wrap", compact: compact) { store.send(.wrapToggled) }
            Button { store.send(store.isFollowing ? .pausePressed : .followPressed) } label: {
                toolLabel(store.isFollowing ? "Pause" : "Follow", store.isFollowing ? "pause.fill" : "arrow.down.to.line", compact: compact)
            }
            .buttonStyle(.castle(store.isFollowing ? .secondary : .primary, size: compact ? .controlIcon : .regular)).help(store.isFollowing ? "Pause" : "Follow")
            .accessibilityIdentifier("logs-follow")
            Button { store.send(.copyPressed) } label: { toolLabel(store.copied ? "Copied" : "Copy", store.copied ? "checkmark" : "doc.on.doc", compact: compact) }
                .buttonStyle(.castle(.secondary, size: compact ? .controlIcon : .regular)).keyboardShortcut("c", modifiers: [.command, .shift]).help("Copy")
                .disabled(store.lines.isEmpty).accessibilityIdentifier("logs-copy")
            Button { store.send(.savePressed) } label: { toolLabel("Save", "square.and.arrow.down", compact: compact) }
                .buttonStyle(.castle(.secondary, size: compact ? .controlIcon : .regular)).keyboardShortcut("s", modifiers: .command).help("Save")
                .disabled(store.lines.isEmpty).accessibilityIdentifier("logs-save")
            Button { store.send(.clearPressed) } label: { toolLabel("Clear", "trash", compact: compact) }
                .buttonStyle(.castle(.secondary, size: compact ? .controlIcon : .regular)).keyboardShortcut("k", modifiers: .command).help("Clear")
                .disabled(store.lines.isEmpty).accessibilityIdentifier("logs-clear")
        }
        .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s)
    }

    /// Combined logs: which service's lines show.
    @ViewBuilder private var serviceMenu: some View {
        let title = store.serviceFilter ?? "All Services"
        if isStatic {
            Button {} label: { Text(title).lineLimit(1).fixedSize() }.buttonStyle(.castle(.secondary)).accessibilityIdentifier("logs-service")
        } else {
            Menu {
                Button { store.send(.serviceFilterChanged(nil)) } label: {
                    if store.serviceFilter == nil { Label("All Services", systemImage: "checkmark") } else { Text("All Services") }
                }
                Divider()
                ForEach(store.members.map(\.name), id: \.self) { name in
                    Button { store.send(.serviceFilterChanged(name)) } label: {
                        if store.serviceFilter == name { Label(name, systemImage: "checkmark") } else { Text(name) }
                    }
                }
            } label: { Text(title).lineLimit(1) }
                .menuStyle(.button).buttonStyle(.castle(.secondary)).fixedSize()
                .accessibilityLabel("Show \(title)").accessibilityIdentifier("logs-service")
        }
    }

    private func switchButton(_ title: String, on: Bool, id: String, compact: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) { toolLabel(title, on ? "checkmark.circle.fill" : "circle", compact: compact) }
            .buttonStyle(.castle(on ? .primary : .secondary, size: compact ? .controlIcon : .regular)).help(title)
            .accessibilityValue(on ? "On" : "Off").accessibilityIdentifier(id)
    }

    // MARK: Body

    @ViewBuilder private var content: some View {
        if case let .failed(error) = store.stream, store.lines.isEmpty {
            ErrorScreen(title: "Can't read the logs", sentence: error.message, details: error.recovery, id: "logs-error") { store.send(.reconnect) }
        } else if store.lines.isEmpty {
            VStack(spacing: CastleSpace.s) {
                if store.stream == .connecting { ProgressView().controlSize(.small) }
                Text(store.stream == .ended ? "No log output" : "No log output yet").font(.castle(.callout, .medium))
                Text(store.isCombined
                     ? (store.stream == .ended ? "The project's containers wrote nothing." : "Lines show here as the project's containers write them.")
                     : (store.stream == .ended ? "The container wrote nothing." : "Lines show here as the container writes them.")).font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityElement(children: .combine).accessibilityIdentifier("logs-empty")
        } else {
            list
        }
    }

    private var list: some View {
        ScrollViewReader { proxy in
            Group {
                if isStatic {
                    Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity)
                        .overlay(alignment: .bottomLeading) { VStack(alignment: .leading, spacing: 0) { ForEach(store.shownLines.suffix(30)) { row($0) } } }
                        .clipped()
                } else {
                    // Wrap off: a line runs on and the list scrolls sideways too.
                    ScrollView(store.wrapsLines ? .vertical : [.vertical, .horizontal]) {
                        LazyVStack(alignment: .leading, spacing: 0) { ForEach(store.shownLines) { row($0) } }
                            .padding(.vertical, CastleSpace.xs)
                            // Wrap off: the lines start at the left edge however short they are (a sideways scroll view centres narrow content).
                            .frame(minWidth: store.wrapsLines ? nil : listWidth, alignment: .leading)
                    }
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { listWidth = $0 }
                    .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.containerSize.height >= $0.contentSize.height - 24 } action: { _, now in atBottom = now }
                    .onScrollPhaseChange { _, phase in
                        if phase == .interacting, store.isFollowing, !atBottom { store.send(.userScrolledUp) }
                    }
                }
            }
            .onChange(of: store.lines.last?.id) { _, last in
                if store.isFollowing, let last { proxy.scrollTo(last, anchor: .bottom) }
            }
            .onChange(of: store.currentMatchID) { _, id in
                if let id { proxy.scrollTo(id, anchor: .center) }
            }
            .onChange(of: store.isFollowing) { _, on in
                if on, let last = store.lines.last?.id { proxy.scrollTo(last, anchor: .bottom) }
            }
        }
        .accessibilityValue("\(store.wrapsLines ? "Wrapped" : "Not wrapped"), \(Int(store.textSize)) pt")
        .accessibilityIdentifier("logs-list")
    }

    private func row(_ entry: LogEntry) -> some View {
        let selected = store.selection.contains(entry.id)
        let current = store.currentMatchID == entry.id
        return Text(LogRowText.attributed(entry, timestamps: store.showsTimestamps, colours: store.rendersColours, search: store.search, current: current, palette: p))
            .font(.system(size: store.textSize, design: .monospaced)).lineSpacing(2)
            .lineLimit(store.wrapsLines ? nil : 1)
            .fixedSize(horizontal: !store.wrapsLines, vertical: false)
            .frame(maxWidth: store.wrapsLines ? .infinity : nil, alignment: .leading)
            .padding(.horizontal, CastleSpace.l).padding(.vertical, 1)
            .background(selected ? p.rowSelected : (current ? p.accentSoft : .clear))
            .contentShape(Rectangle())
            .onTapGesture {
                var ids = store.selection
                if ids.contains(entry.id) { ids.remove(entry.id) } else { ids.insert(entry.id) }
                store.send(.selectionChanged(ids))
            }
            .id(entry.id)
            .accessibilityIdentifier("logs-row-\(entry.id)")
    }

    // MARK: Footer

    @ViewBuilder private var footer: some View {
        let notes = footerNotes
        if !notes.isEmpty {
            HStack(spacing: CastleSpace.m) {
                ForEach(notes, id: \.id) { note in
                    Text(note.text).font(.castle(.caption)).foregroundStyle(p.text2).accessibilityIdentifier(note.id)
                }
                Spacer()
                if store.stream == .ended || store.stream.isFailed {
                    Button("Reconnect") { store.send(.reconnect) }.buttonStyle(.castle(.primary, size: .small)).accessibilityIdentifier("logs-reconnect")
                }
            }
            .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s)
            .background(p.card)
        }
    }

    private var footerNotes: [(id: String, text: String)] {
        var notes: [(String, String)] = []
        if store.stream == .ended { notes.append(("logs-ended-note", store.isCombined ? "Every container of the project stopped" : "The container stopped")) }
        if case let .failed(error) = store.stream, !store.lines.isEmpty { notes.append(("logs-failed-note", error.message)) }
        if !store.isFollowing, store.newLinesWhilePaused > 0 {
            notes.append(("logs-new-lines", "\(store.newLinesWhilePaused) new line\(store.newLinesWhilePaused == 1 ? "" : "s")"))
        }
        if store.droppedLines > 0 { notes.append(("logs-dropped-note", "Older lines were left out (showing the newest \(PlainSize.count(LogsFeature.capacity)))")) }
        return notes
    }
}

extension LogsFeature.State.StreamState {
    var isFailed: Bool { if case .failed = self { true } else { false } }
}

/// Builds the styled text of one row.
enum LogRowText {
    static func attributed(_ entry: LogEntry, timestamps: Bool, colours: Bool, search: String, current: Bool, palette p: Palette) -> AttributedString {
        var result = AttributedString()
        if timestamps, let time = entry.line.time {
            var stamp = AttributedString(LogFormat.timestamp(time) + "  ")
            stamp.foregroundColor = p.text3
            result += stamp
        }
        if let source = entry.source {
            var prefix = AttributedString(source + " | ")
            prefix.foregroundColor = OutlineHue.of(source).color
            prefix.inlinePresentationIntent = .stronglyEmphasized
            result += prefix
        }
        let runs = colours ? AnsiText.runs(entry.line.text) : [AnsiText.Run(AnsiText.strip(entry.line.text))]
        var body = AttributedString()
        for run in runs {
            var part = AttributedString(run.text)
            if entry.line.stream == .stderr { part.foregroundColor = p.redInk }
            else if let colour = run.colour { part.foregroundColor = ink(colour, p) }
            if run.bold { part.inlinePresentationIntent = .stronglyEmphasized }
            body += part
        }
        let plain = String(body.characters)
        for range in LogFormat.ranges(of: search, in: plain) {
            let start = plain.distance(from: plain.startIndex, to: range.lowerBound)
            let length = plain.distance(from: range.lowerBound, to: range.upperBound)
            let a = body.index(body.startIndex, offsetByCharacters: start)
            let b = body.index(a, offsetByCharacters: length)
            body[a..<b].backgroundColor = current ? p.orange.opacity(0.55) : p.orangeBg
        }
        return result + body
    }

    static func ink(_ c: AnsiText.Colour, _ p: Palette) -> Color {
        switch c {
        case .red: p.redInk
        case .green: p.greenInk
        case .yellow: p.orangeInk
        case .blue, .cyan: p.link
        case .magenta: p.accent
        case .grey: p.text3
        }
    }
}
