import DeskKit
import Foundation

/// The words of a failed machine action for the row and the toast: colima's raw log line (`time=… level=fatal msg="…"`) becomes its message,
/// and a next step follows (the error's own recovery, else a general one).
public enum MachineFailureText {
    /// The `msg=` of a logfmt line, or the text unchanged when it is not one. Takes the last `msg=` of a text with several lines.
    public static func message(_ raw: String) -> String {
        let lines = raw.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let logfmt = lines.filter { $0.contains("level=") && $0.contains("msg=") }
        guard let line = logfmt.last(where: { $0.contains("level=fatal") || $0.contains("level=error") }) ?? logfmt.last, let range = line.range(of: "msg=") else {
            return raw.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        let rest = line[range.upperBound...]
        guard rest.first == "\"" else { return String(rest.prefix { $0 != " " }) }
        var out = ""
        var escaped = false
        for character in rest.dropFirst() {
            if escaped { out.append(character); escaped = false } else if character == "\\" { escaped = true } else if character == "\"" { break } else { out.append(character) }
        }
        return out
    }

    /// The sentence a person reads: the message, then what to do next.
    public static func sentence(_ error: DeskError, nextStep: String = "Check the machine’s Logs tab, then try again.") -> String {
        var text = message(error.message)
        if let last = text.last, !".!?".contains(last) { text += "." }
        return "\(text) \(error.recovery.map { $0.hasSuffix(".") ? $0 : $0 + "." } ?? nextStep)"
    }

    /// Colima's message alone, ended, without the long command hint (the create sheet's words): "error starting vm: exit status 1."
    public static func short(_ error: DeskError) -> String {
        var text = message(error.message)
        if let last = text.last, !".!?".contains(last) { text += "." }
        return text
    }
}
