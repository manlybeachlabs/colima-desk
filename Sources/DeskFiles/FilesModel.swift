import DeskKit
import Foundation

/// Pure rules of the Files tab: paths, the path bar, sorting, what can be previewed.
public enum FilesMath {
    /// Text files up to this size show a preview.
    public static let previewLimit = 256 * 1024
    /// A download reads at most this much.
    public static let downloadLimit = 64 * 1024 * 1024

    public enum Column: String, Equatable, Sendable, CaseIterable { case name, size, modified }

    public struct Crumb: Equatable, Identifiable, Sendable {
        public var name: String
        public var path: String
        public var id: String { path }
    }

    /// The path bar: "/" then one part per folder.
    public static func crumbs(_ path: String) -> [Crumb] {
        var result = [Crumb(name: "/", path: "/")]
        var current = ""
        for part in path.split(separator: "/") {
            current += "/" + part
            result.append(Crumb(name: String(part), path: current))
        }
        return result
    }

    /// The path bar from a root: the root first (a volume's "/volume"), then one part per folder under it.
    public static func crumbs(_ path: String, root: String) -> [Crumb] {
        guard root != "/" else { return crumbs(path) }
        return crumbs(path).filter { isInside($0.path, root: root) }
    }

    /// Whether `path` is `root` or under it.
    public static func isInside(_ path: String, root: String) -> Bool {
        root == "/" || path == root || path.hasPrefix(root.hasSuffix("/") ? root : root + "/")
    }

    public static func parent(of path: String) -> String {
        let parts = path.split(separator: "/").dropLast()
        return parts.isEmpty ? "/" : "/" + parts.joined(separator: "/")
    }

    /// A link's target as a full path (relative targets count from the link's folder), `.`/`..` resolved.
    public static func resolve(link: FileEntry) -> String? {
        guard let target = link.linkTarget, !target.isEmpty else { return nil }
        var parts: [Substring] = target.hasPrefix("/") ? [] : parent(of: link.path).split(separator: "/")
        for part in target.split(separator: "/") {
            if part == "." { continue }
            if part == ".." { _ = parts.popLast() } else { parts.append(part) }
        }
        return "/" + parts.joined(separator: "/")
    }

    /// Folders first, then the rest; each group in the chosen order (ties break by name).
    public static func sorted(_ entries: [FileEntry], by column: Column, ascending: Bool) -> [FileEntry] {
        func before(_ a: FileEntry, _ b: FileEntry) -> Bool {
            let byName = a.name.localizedStandardCompare(b.name) == .orderedAscending
            switch column {
            case .name: return ascending ? byName : a.name.localizedStandardCompare(b.name) == .orderedDescending
            case .size:
                if a.size != b.size { return ascending ? a.size < b.size : a.size > b.size }
                return byName
            case .modified:
                let (x, y) = (a.modified ?? .distantPast, b.modified ?? .distantPast)
                if x != y { return ascending ? x < y : x > y }
                return byName
            }
        }
        let folders = entries.filter { $0.kind == .directory }.sorted(by: before)
        let rest = entries.filter { $0.kind != .directory }.sorted(by: before)
        return folders + rest
    }

    public enum PreviewDecision: Equatable, Sendable { case read, noPreview(String) }

    /// Whether a file is read for a preview, decided before any byte is fetched.
    public static func previewDecision(for entry: FileEntry) -> PreviewDecision {
        switch entry.kind {
        case .directory: .noPreview("This is a folder")
        case .symlink: .noPreview("This is a link to \(entry.linkTarget ?? "another path")")
        case .other: .noPreview("This kind of file has no preview")
        case .file: entry.size > Int64(previewLimit) ? .noPreview("Too big to preview (\(FilesText.size(entry.size)))") : .read
        }
    }

    /// Text of the bytes, or nil when they are not text.
    public static func text(of data: Data) -> String? {
        guard !data.contains(0) else { return nil }
        return String(data: data, encoding: .utf8)
    }
}
