import DeskKit
import Foundation

/// Reads a profile's `colima.yaml` into a MachineConfig. A small reader for the subset Colima writes
/// (maps, lists of scalars or maps, inline `[]`/`{}`/`[a, b]`, comments).
public enum ColimaConfigFile {
    indirect enum Node: Equatable {
        case scalar(String)
        case map([(String, Node)])
        case list([Node])

        static func == (lhs: Node, rhs: Node) -> Bool { String(describing: lhs) == String(describing: rhs) }

        subscript(key: String) -> Node? {
            guard case .map(let pairs) = self else { return nil }
            return pairs.first { $0.0 == key }?.1
        }
        var text: String? { if case .scalar(let s) = self { s } else { nil } }
        var items: [Node] { if case .list(let l) = self { l } else { [] } }
    }

    /// `<state folder>/<name>/colima.yaml`. The folder is the one Colima uses: `$COLIMA_HOME`, else `~/.colima` when it exists,
    /// else `$XDG_CONFIG_HOME/colima` (default `~/.config/colima`) when that exists, else `~/.colima`.
    public static func url(profile: String, environment: [String: String]) -> URL {
        URL(filePath: stateFolder(environment: environment)).appending(path: profile).appending(path: "colima.yaml")
    }

    public static func stateFolder(environment: [String: String]) -> String {
        if let home = environment["COLIMA_HOME"], !home.isEmpty { return home }
        let user = environment["HOME"].flatMap { $0.isEmpty ? nil : $0 } ?? NSHomeDirectory()
        let dotColima = user + "/.colima"
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: dotColima, isDirectory: &isDirectory), isDirectory.boolValue { return dotColima }
        let xdg = environment["XDG_CONFIG_HOME"].flatMap { $0.isEmpty ? nil : $0 } ?? (user + "/.config")
        if FileManager.default.fileExists(atPath: xdg + "/colima", isDirectory: &isDirectory), isDirectory.boolValue { return xdg + "/colima" }
        return dotColima
    }

    public static func parse(_ yaml: String, name: String) -> MachineConfig {
        let root = parseDocument(yaml)
        var config = MachineConfig(name: name)
        if let v = root["cpu"]?.text.flatMap(Int.init) { config.cpus = v }
        if let v = root["memory"]?.text.flatMap(Double.init) { config.memoryGiB = v }
        if let v = root["disk"]?.text.flatMap(Int.init) { config.diskGiB = v }
        if let v = root["rootDisk"]?.text.flatMap(Int.init) { config.rootDiskGiB = v }
        if let v = root["vmType"]?.text.flatMap(VMType.init(rawValue:)) { config.vmType = v }
        if let v = root["runtime"]?.text.flatMap(ContainerRuntime.init(rawValue:)) { config.runtime = v }
        if let v = root["arch"]?.text.flatMap(MachineArch.init(rawValue:)) { config.arch = v }
        if let v = root["mountType"]?.text.flatMap(MountType.init(rawValue:)) { config.mountType = v }
        if let v = root["portForwarder"]?.text.flatMap(PortForwarder.init(rawValue:)) { config.portForwarder = v }
        if let v = root["rosetta"]?.text { config.vzRosetta = v == "true" }
        if let v = root["forwardAgent"]?.text { config.sshAgent = v == "true" }
        if let v = root["hostname"]?.text, !v.isEmpty { config.hostname = v }
        if let k = root["kubernetes"] {
            config.kubernetes = k["enabled"]?.text == "true"
            if let v = k["version"]?.text, !v.isEmpty { config.kubernetesVersion = v }
        }
        if let n = root["network"] {
            let address = n["address"]?.text
            config.networkAddress = address == "true"
            config.dns = (n["dns"] ?? root["dns"])?.items.compactMap(\.text) ?? []
        } else {
            config.dns = root["dns"]?.items.compactMap(\.text) ?? []
        }
        config.mounts = root["mounts"]?.items.compactMap { item in
            item["location"]?.text.map { MachineMount(location: $0, writable: item["writable"]?.text == "true") }
        } ?? []
        if case .map(let pairs)? = root["env"] {
            for (key, value) in pairs { config.env[key] = value.text ?? "" }
        }
        return config
    }

    // MARK: Parser

    struct Line { var indent: Int; var text: String }

    static func parseDocument(_ yaml: String) -> Node {
        let lines: [Line] = yaml.split(separator: "\n", omittingEmptySubsequences: false).compactMap { raw in
            let stripped = stripComment(String(raw))
            let trimmed = stripped.trimmingCharacters(in: .whitespaces)
            guard !trimmed.isEmpty, trimmed != "---" else { return nil }
            return Line(indent: stripped.prefix { $0 == " " }.count, text: trimmed)
        }
        var index = 0
        return parseBlock(lines, &index, indent: lines.first?.indent ?? 0)
    }

    private static func parseBlock(_ lines: [Line], _ index: inout Int, indent: Int) -> Node {
        guard index < lines.count else { return .map([]) }
        if lines[index].text.hasPrefix("- ") || lines[index].text == "-" { return parseList(lines, &index, indent: indent) }
        var pairs: [(String, Node)] = []
        while index < lines.count, lines[index].indent == indent, !lines[index].text.hasPrefix("- ") {
            let line = lines[index]
            index += 1
            guard let (key, rest) = splitKey(line.text) else { continue }
            pairs.append((key, valueNode(rest, lines, &index, parentIndent: indent)))
        }
        return .map(pairs)
    }

    private static func parseList(_ lines: [Line], _ index: inout Int, indent: Int) -> Node {
        var items: [Node] = []
        while index < lines.count, lines[index].indent == indent, lines[index].text.hasPrefix("-") {
            let line = lines[index]
            let rest = String(line.text.dropFirst()).trimmingCharacters(in: .whitespaces)
            if rest.isEmpty { index += 1; items.append(nextBlock(lines, &index, parentIndent: indent)); continue }
            if splitKey(rest) != nil, !rest.hasPrefix("\""), !rest.hasPrefix("'") {
                // "- key: value" opens a map whose further keys sit at indent + 2.
                var sub = lines
                sub[index] = Line(indent: indent + 2, text: rest)
                var j = index
                items.append(parseBlock(sub, &j, indent: indent + 2))
                index = j
            } else {
                index += 1
                items.append(inline(rest))
            }
        }
        return .list(items)
    }

    private static func valueNode(_ rest: String, _ lines: [Line], _ index: inout Int, parentIndent: Int) -> Node {
        if !rest.isEmpty { return inline(rest) }
        if index < lines.count, lines[index].indent > parentIndent || (lines[index].indent == parentIndent && lines[index].text.hasPrefix("- ")) {
            return parseBlock(lines, &index, indent: lines[index].indent)
        }
        return .scalar("")
    }

    private static func nextBlock(_ lines: [Line], _ index: inout Int, parentIndent: Int) -> Node {
        guard index < lines.count, lines[index].indent > parentIndent else { return .scalar("") }
        return parseBlock(lines, &index, indent: lines[index].indent)
    }

    private static func inline(_ value: String) -> Node {
        if value == "[]" { return .list([]) }
        if value == "{}" { return .map([]) }
        if value.hasPrefix("["), value.hasSuffix("]") {
            let inner = value.dropFirst().dropLast()
            return .list(inner.split(separator: ",").map { .scalar(unquote($0.trimmingCharacters(in: .whitespaces))) })
        }
        return .scalar(unquote(value))
    }

    private static func splitKey(_ text: String) -> (String, String)? {
        var quote: Character?
        for (offset, ch) in text.enumerated() {
            if let q = quote { if ch == q { quote = nil }; continue }
            if ch == "\"" || ch == "'" { quote = ch; continue }
            if ch == ":" {
                let after = text.index(text.startIndex, offsetBy: offset + 1)
                if after == text.endIndex || text[after] == " " {
                    let key = unquote(String(text[..<text.index(text.startIndex, offsetBy: offset)]))
                    return (key, String(text[after...]).trimmingCharacters(in: .whitespaces))
                }
            }
        }
        return nil
    }

    private static func unquote(_ s: String) -> String {
        if s.count >= 2, (s.hasPrefix("\"") && s.hasSuffix("\"")) || (s.hasPrefix("'") && s.hasSuffix("'")) { return String(s.dropFirst().dropLast()) }
        return s
    }

    private static func stripComment(_ line: String) -> String {
        var quote: Character?
        var previous: Character = " "
        for (offset, ch) in line.enumerated() {
            if let q = quote { if ch == q { quote = nil } } else if ch == "\"" || ch == "'" { quote = ch } else if ch == "#", previous == " " {
                return String(line.prefix(offset))
            }
            previous = ch
        }
        return line
    }
}
