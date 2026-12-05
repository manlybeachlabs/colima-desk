import DeskKit
import Foundation

/// Kubernetes contexts from `$KUBECONFIG` files, read and switched with a small line reader (no YAML library): only
/// `current-context:` is ever rewritten, so the rest of the file stays as it is.
struct KubeConfigFiles: Sendable {
    let files: [String]

    init(environment: HostEnvironment) { files = environment.kubeConfigFiles }

    struct Parsed: Equatable {
        var current: String?
        var contexts: [(name: String, cluster: String)] = []
        var servers: [String: String] = [:]

        static func == (a: Parsed, b: Parsed) -> Bool {
            a.current == b.current && a.servers == b.servers && a.contexts.map(\.name) == b.contexts.map(\.name)
        }
    }

    /// Reads one kubeconfig text.
    static func parse(_ text: String) -> Parsed {
        var parsed = Parsed()
        var section = ""
        var itemName: String?
        var itemCluster: String?
        var itemServer: String?
        var itemIndent = -1

        func flush() {
            if let name = itemName {
                if section == "contexts" { parsed.contexts.append((name, itemCluster ?? "")) }
                if section == "clusters", let server = itemServer { parsed.servers[name] = server }
            }
            itemName = nil; itemCluster = nil; itemServer = nil; itemIndent = -1
        }

        for raw in text.split(separator: "\n", omittingEmptySubsequences: true) {
            var line = String(raw)
            if let hash = line.firstIndex(of: "#"), line[..<hash].allSatisfy({ $0 == " " }) { continue }
            if line.hasPrefix("---") || line.hasPrefix("...") { continue }
            if let first = line.first, first != " " && first != "-" {
                flush()
                let (key, value) = split(line)
                section = key
                if key == "current-context" { parsed.current = value.isEmpty ? nil : value }
                continue
            }
            let indent = line.prefix { $0 == " " }.count
            line = String(line.dropFirst(indent))
            var keyIndent = indent
            if line.hasPrefix("- ") || line == "-" {
                flush()
                itemIndent = indent + 2
                line = String(line.dropFirst(2))
                keyIndent = itemIndent
            } else if line.hasPrefix("-") && indent == 0 {
                flush(); itemIndent = 2; line = String(line.dropFirst(1)); keyIndent = 2
            }
            let (key, value) = split(line)
            if key == "name", keyIndent == itemIndent { itemName = value }
            else if key == "cluster", section == "contexts", !value.isEmpty { itemCluster = value }
            else if key == "server", section == "clusters" { itemServer = value }
        }
        flush()
        return parsed
    }

    private static func split(_ line: String) -> (String, String) {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard let colon = trimmed.firstIndex(of: ":") else { return (trimmed, "") }
        let key = String(trimmed[..<colon])
        var value = String(trimmed[trimmed.index(after: colon)...]).trimmingCharacters(in: .whitespaces)
        if value.count >= 2, let q = value.first, q == "\"" || q == "'", value.last == q { value = String(value.dropFirst().dropLast()) }
        return (key, value)
    }

    private func read(_ path: String) -> String? {
        FileManager.default.contents(atPath: path).map { String(decoding: $0, as: UTF8.self) }
    }

    func list() -> [DeskContext] {
        var current: String?
        var contexts: [(String, String)] = []
        var servers: [String: String] = [:]
        for path in files {
            guard let text = read(path) else { continue }
            let parsed = Self.parse(text)
            if current == nil { current = parsed.current }
            for context in parsed.contexts where !contexts.contains(where: { $0.0 == context.name }) { contexts.append((context.name, context.cluster)) }
            servers.merge(parsed.servers) { first, _ in first }
        }
        return contexts.map { DeskContext(name: $0.0, endpoint: servers[$0.1] ?? "", isCurrent: $0.0 == current) }
    }

    func use(_ name: String) throws {
        guard list().contains(where: { $0.name == name }) else {
            throw DeskError(.invalidInput, "No Kubernetes context named \(name)", recovery: "Choose one of the contexts listed by `cdesk context show`")
        }
        // The file that already holds current-context, else the first one that exists.
        let target = files.first { path in read(path).map { Self.parse($0).current != nil } ?? false } ?? files.first { read($0) != nil }
        guard let path = target, let text = read(path) else { return }
        var lines = text.components(separatedBy: "\n")
        if let index = lines.firstIndex(where: { $0.hasPrefix("current-context:") }) {
            lines[index] = "current-context: \(name)"
        } else {
            if lines.last == "" { lines.removeLast() }
            lines.append("current-context: \(name)")
            lines.append("")
        }
        do { try lines.joined(separator: "\n").write(toFile: path, atomically: true, encoding: .utf8) }
        catch { throw DeskError(.permissionDenied, "Cannot write the kubeconfig file", recovery: "Check the permissions of \(path)") }
    }
}
