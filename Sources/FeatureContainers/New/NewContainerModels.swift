import DeskKit
import Foundation

/// The pure rules and words of the New Container sheet (r5 §5.2, synthesis §5).
public enum NewContainerText {
    // MARK: Words

    public static let title = "New Container"
    public static func message(machine: String) -> String { "Runs on the Colima machine \(machine)." }
    public static let namePlaceholder = "Docker picks a name"
    public static let platformAuto = "auto"
    public static let amd64Help = "amd64 runs through Rosetta or QEMU on this machine."
    public static let removeAfterStopHelp = "Automatically delete the container after it stops. (--rm)"
    public static let restartHelp = "Whether to restart the container automatically if it stops or if Colima restarts. (--restart)"
    public static let portsHelp = "Reach a port on this Mac at localhost:<host port>. (-p)"
    public static let environmentHelp = "(-e)"
    public static let volumesHelp = "Mac folders must be inside a folder the machine mounts (Edit Machine > Mounts)."
    public static let commandHelp = "Command to run in the container"
    public static let entrypointHelp = "If set, command will be passed to the entrypoint instead of shell. (--entrypoint)"
    public static let workingDirHelp = "Working directory for the command. (--workdir)"
    public static let privilegedHelp = "Allow access to privileged APIs and resources. (--privileged)"
    public static let defaultPlaceholder = "default"
    public static let helpURL = URL(string: "https://docs.docker.com/reference/cli/docker/container/run/")!

    public static func nameTaken(_ name: String, machine: String) -> String { "A container named \(name) already exists on \(machine)." }
    public static func startFailed(_ name: String, message: String) -> String { "Created \(name), but it couldn't start: \(message)" }
    public static func toast(_ name: String, started: Bool) -> String { started ? "Started \(name)" : "Created \(name)" }

    /// "Pulling postgres:17 · 34 of 120 MB" (bytes summed over the layers that said their size), "Pulling postgres:17" before any size.
    public static func pulling(_ image: String, current: Int64, total: Int64) -> String {
        guard total > 0 else { return "Pulling \(image)" }
        return "Pulling \(image) · \(megabytes(current)) of \(megabytes(total)) MB"
    }

    static func megabytes(_ bytes: Int64) -> String { String(Int((Double(bytes) / 1_000_000).rounded())) }

    // MARK: Rules

    /// Docker's reference rules, as one sentence when broken; nil when fine or empty (the same rules as the Pull sheet).
    public static func imageProblem(_ text: String) -> String? {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty { return nil }
        if trimmed.contains(where: \.isWhitespace) { return "An image name has no spaces" }
        let parts = split(trimmed)
        if parts.repository.isEmpty { return "Add the image name before the tag" }
        if parts.tag?.isEmpty == true { return "Add a tag after the colon, or remove the colon" }
        let allowed = Set("abcdefghijklmnopqrstuvwxyz0123456789._-/:")
        if parts.repository.contains(where: { !allowed.contains($0) }) { return "Image names use lowercase letters, digits and . _ - /" }
        if parts.repository.hasPrefix("/") || parts.repository.hasSuffix("/") || parts.repository.contains("//") { return "Check the slashes in the image name" }
        if let tag = parts.tag, tag.count > 128 || tag.contains(where: { !($0.isLetter || $0.isNumber || "._-".contains($0)) }) {
            return "A tag uses letters, digits and . _ -"
        }
        return nil
    }

    /// `prom/prometheus:v3.0.0` into repository and tag; a colon before a slash is a registry port, not a tag.
    static func split(_ reference: String) -> (repository: String, tag: String?) {
        let lastSlash = reference.lastIndex(of: "/")
        if let colon = reference.lastIndex(of: ":"), lastSlash.map({ colon > $0 }) ?? true {
            return (String(reference[..<colon]), String(reference[reference.index(after: colon)...]))
        }
        return (reference, nil)
    }

    /// Docker's container name rule (`[a-zA-Z0-9][a-zA-Z0-9_.-]+`); nil when fine or empty.
    public static func nameProblem(_ name: String) -> String? {
        if name.isEmpty { return nil }
        let first = Set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")
        let rest = first.union("_.-")
        guard name.count >= 2, let head = name.first, first.contains(head), name.dropFirst().allSatisfy({ rest.contains($0) }) else {
            return "Use two or more letters, digits, dashes, dots and underscores, starting with a letter or digit"
        }
        return nil
    }

    /// Splits a command line as a shell would for words: spaces separate, single and double quotes group, a backslash escapes.
    public static func shellSplit(_ text: String) -> [String] {
        var words: [String] = []
        var current = ""
        var inWord = false
        var quote: Character?
        var escaped = false
        for ch in text {
            if escaped { current.append(ch); escaped = false; inWord = true; continue }
            if ch == "\\" && quote != "'" { escaped = true; continue }
            if let q = quote {
                if ch == q { quote = nil } else { current.append(ch) }
                continue
            }
            if ch == "\"" || ch == "'" { quote = ch; inWord = true; continue }
            if ch.isWhitespace {
                if inWord { words.append(current); current = ""; inWord = false }
                continue
            }
            current.append(ch)
            inWord = true
        }
        if inWord { words.append(current) }
        return words
    }

    /// Pasted text with several `KEY=value` lines (a `.env` file): one pair per line, blank lines and `#` comments skipped, `export ` dropped.
    /// nil when the text is a single line (an ordinary paste into one field).
    public static func envLines(_ text: String) -> [(key: String, value: String)]? {
        let lines = text.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        guard lines.count > 1 || (lines.count == 1 && text.contains(where: \.isNewline)) else { return nil }
        return lines.map { line in
            let line = line.hasPrefix("export ") ? String(line.dropFirst(7)) : line
            guard let eq = line.firstIndex(of: "=") else { return (line, "") }
            return (String(line[..<eq]), String(line[line.index(after: eq)...]))
        }
    }

    /// Environment key rule: not empty, no spaces, no `=`.
    public static func envKeyProblem(_ key: String) -> String? {
        if key.isEmpty { return "Add a name for the variable" }
        if key.contains(where: { $0.isWhitespace || $0 == "=" }) { return "A variable name has no spaces or =" }
        return nil
    }
}
