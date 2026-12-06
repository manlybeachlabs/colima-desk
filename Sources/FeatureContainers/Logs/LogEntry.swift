import DeskKit
import Foundation

/// One line in the Logs view: the engine's line with a number that never repeats, so rows keep their identity while old lines drop off.
public struct LogEntry: Equatable, Identifiable, Sendable {
    public var id: Int
    public var line: LogLine
    /// In a project's combined logs: the service that wrote the line (`web`). nil for one container's logs.
    public var source: String?
    public init(id: Int, line: LogLine, source: String? = nil) { self.id = id; self.line = line; self.source = source }
}

/// A member of a project whose lines the combined logs show.
public struct LogMember: Equatable, Hashable, Sendable {
    public var id: String
    /// The prefix of its lines: the service, with the replica when two share it (`web 2`).
    public var name: String
    public init(id: String, name: String) { self.id = id; self.name = name }
}

/// A line read from one member of a project.
public struct SourcedLogLine: Equatable, Sendable {
    public var source: String
    public var line: LogLine
    public init(source: String, line: LogLine) { self.source = source; self.line = line }
}

/// The words a log line is copied and saved as. Pure functions of the line and the two display switches.
public enum LogFormat {
    static let time: Date.FormatStyle = .dateTime.hour(.twoDigits(amPM: .omitted)).minute().second().secondFraction(.fractional(3)).locale(Locale(identifier: "en_US_POSIX"))

    /// The time of a line, `14:03:07.250`.
    public static func timestamp(_ date: Date) -> String { date.formatted(time) }

    /// A line as text: optional time, `[stderr]` tag for stderr, text without colour codes.
    public static func text(_ line: LogLine, timestamps: Bool, source: String? = nil) -> String {
        var parts: [String] = []
        if timestamps, let time = line.time { parts.append(timestamp(time)) }
        if let source { parts.append("\(source) |") }
        if line.stream == .stderr { parts.append("[stderr]") }
        parts.append(AnsiText.strip(line.text))
        return parts.joined(separator: " ")
    }

    /// Ranges of `needle` in `text`, case-insensitive, not overlapping. Empty needle gives none.
    public static func ranges(of needle: String, in text: String) -> [Range<String.Index>] {
        guard !needle.isEmpty else { return [] }
        var found: [Range<String.Index>] = []
        var from = text.startIndex
        while from < text.endIndex, let r = text.range(of: needle, options: [.caseInsensitive, .diacriticInsensitive], range: from..<text.endIndex) {
            found.append(r)
            from = r.upperBound
        }
        return found
    }
}
