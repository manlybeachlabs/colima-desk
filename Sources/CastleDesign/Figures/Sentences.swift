import Foundation

/// Sentences put side by side, with their stop: a part that does not end its sentence gets a full stop, a part that does (a stop, `!`, `?`, `…`, `:`) is left as it is, an empty part is left out.
/// A figure or a list joined with " · " is not a sentence and is not joined here.
public enum Sentences {
    /// What may end a part: it needs no stop of ours.
    private static let enders: Set<Character> = [".", "!", "?", "…", ":", ";", "”", "’"]

    /// "Stopped: Starts when used" becomes "Stopped: Starts when used"; "Idle" and "5 containers" become "Idle. 5 containers"
    public static func join(_ parts: [String?]) -> String {
        let kept = parts.compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        return kept.enumerated().map { index, part in
            guard index < kept.count - 1, let last = part.last, !enders.contains(last) else { return part }
            return part + "."
        }.joined(separator: " ")
    }

    public static func join(_ parts: String?...) -> String { join(parts) }

    /// One sentence ends with its stop (the last part of a line keeps what it was given).
    public static func ended(_ part: String) -> String {
        guard let last = part.last, !enders.contains(last) else { return part }
        return part + "."
    }
}
