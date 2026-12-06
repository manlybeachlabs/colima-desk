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

extension Sentences {
    /// A delete that cannot be taken back: "<consequence>. This can't be undone." ("Its data is deleted. This can't be undone.").
    public static func cannotUndo(consequence: String) -> String { "\(ended(consequence)) This can't be undone." }

    /// Colima is not installed, said the same way everywhere (pages, first run, Settings, menu bar).
    public static let notInstalledTitle = "Colima is not installed"
    public static let notInstalledLine = "Install it with Homebrew:"
    public static let notInstalledCommand = "brew install colima"
    public static let checkAgain = "Check Again"
    /// The menu bar's header.
    public static let notInstalledHeader = "Colima not installed"
}

/// Busy and loading words: verb + object + "…" (never "Working…").
public enum ProgressWord {
    public enum Verb: String, Sendable, CaseIterable {
        case starting, stopping, restarting, creating, deleting, applying, pulling, loading

        var word: String {
            switch self {
            case .starting: "Starting"
            case .stopping: "Stopping"
            case .restarting: "Restarting"
            case .creating: "Creating"
            case .deleting: "Deleting"
            case .applying: "Applying changes to"
            case .pulling: "Pulling"
            case .loading: "Loading"
            }
        }
    }

    /// "Loading containers…" (shown only after 300 ms).
    public static func loading(_ noun: String) -> String { "Loading \(noun)…" }

    /// "Starting default…", "Applying changes to work…".
    public static func busy(_ verb: Verb, _ object: String) -> String { "\(verb.word) \(object)…" }
}
