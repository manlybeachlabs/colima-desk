import Foundation

/// Builds a ustar archive from a small fake tree.
enum FakeTar {
    struct Entry {
        var path: String
        var isDirectory: Bool
        var content: [UInt8]
        var mode: Int
        var mtime: Date
        /// Set for a symbolic link (typeflag 2).
        var linkName: String? = nil
    }

    static func octal(_ value: Int, width: Int) -> [UInt8] {
        let text = String(value, radix: 8)
        let padded = String(repeating: "0", count: max(0, width - 1 - text.count)) + text
        return Array(padded.utf8) + [0]
    }

    static func header(_ e: Entry) -> [UInt8] {
        var h = [UInt8](repeating: 0, count: 512)
        func put(_ bytes: [UInt8], at off: Int) { for (i, b) in bytes.enumerated() { h[off + i] = b } }
        var name = e.path
        if e.isDirectory && !name.hasSuffix("/") { name += "/" }
        put(Array(name.utf8.prefix(100)), at: 0)
        put(octal(e.mode, width: 8), at: 100)
        put(octal(0, width: 8), at: 108)
        put(octal(0, width: 8), at: 116)
        put(octal(e.isDirectory || e.linkName != nil ? 0 : e.content.count, width: 12), at: 124)
        put(octal(Int(e.mtime.timeIntervalSince1970), width: 12), at: 136)
        put([UInt8](repeating: 0x20, count: 8), at: 148)
        h[156] = e.linkName != nil ? UInt8(ascii: "2") : e.isDirectory ? UInt8(ascii: "5") : UInt8(ascii: "0")
        if let link = e.linkName { put(Array(link.utf8.prefix(100)), at: 157) }
        put(Array("ustar".utf8) + [0], at: 257)
        put(Array("00".utf8), at: 263)
        let sum = h.reduce(0) { $0 + Int($1) }
        put(Array(String(format: "%06o", sum).utf8) + [0, 0x20], at: 148)
        return h
    }

    static func archive(_ entries: [Entry]) -> [UInt8] {
        var out: [UInt8] = []
        for e in entries {
            out += header(e)
            if !e.isDirectory && e.linkName == nil {
                out += e.content
                let pad = (512 - e.content.count % 512) % 512
                out += [UInt8](repeating: 0, count: pad)
            }
        }
        out += [UInt8](repeating: 0, count: 1024)
        return out
    }
}

/// The fake file tree every container shows, plus the files of the volumes it mounts.
enum FakeTree {
    /// The files put into each volume (Import from File…), by volume name and path inside it; a volume without any shows a README.
    private static let volumeLock = NSLock()
    nonisolated(unsafe) private static var volumeContent: [String: [String: [UInt8]]] = [:]

    static func setVolumeFiles(_ name: String, _ files: [String: [UInt8]]) {
        volumeLock.lock(); defer { volumeLock.unlock() }
        volumeContent[name, default: [:]].merge(files) { $1 }
    }

    static func volumeFiles(_ name: String) -> [String: [UInt8]] {
        volumeLock.lock(); defer { volumeLock.unlock() }
        return volumeContent[name] ?? ["README.txt": Array("The data of the volume \(name).\n".utf8)]
    }

    /// The directories of the tree for this container: the image's, the volume mounts and the folders inside the volumes.
    static func directories(for c: FakeContainer) -> [String] {
        var all = Set(directories)
        for m in c.mounts where m.type == "volume" {
            let root = normalize(m.destination)
            all.insert(root)
            for path in volumeFiles(m.name ?? "").keys {
                var parts = path.split(separator: "/").dropLast()
                while !parts.isEmpty { all.insert(root + "/" + parts.joined(separator: "/")); parts = parts.dropLast() }
            }
        }
        return all.sorted()
    }

    static func files(for c: FakeContainer) -> [String: [UInt8]] {
        var all = imageFiles(for: c)
        for m in c.mounts where m.type == "volume" {
            let root = normalize(m.destination)
            for (path, content) in volumeFiles(m.name ?? "") where !path.hasSuffix("/") { all[root + "/" + path] = content }
        }
        return all
    }

    static func imageFiles(for c: FakeContainer) -> [String: [UInt8]] {
        [
            "/etc/hostname": Array((String(c.id.prefix(12)) + "\n").utf8),
            "/etc/hosts": Array("127.0.0.1\tlocalhost\n\(c.ip)\t\(c.id.prefix(12))\n".utf8),
            "/etc/os-release": Array("NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\n".utf8),
            "/app/index.html": Array("<!doctype html><title>\(c.name)</title><h1>Hello from \(c.name)</h1>\n".utf8),
            "/app/config.json": Array("{\"name\":\"\(c.name)\",\"debug\":false}\n".utf8),
            "/var/log/app.log": Array("started\nlistening\n".utf8),
            "/usr/share/doc/README": Array("A fake file tree.\n".utf8),
            "/usr/bin/env": Array("#!/bin/sh\n".utf8),
        ]
    }

    /// Symbolic links of the tree, as in Debian and Alpine images (`/bin` is `usr/bin`) plus a link to a file.
    static let links: [String: String] = ["/bin": "usr/bin", "/etc/localtime": "../usr/share/doc/README"]

    /// Where a link points, as an absolute path.
    static func resolve(link path: String) -> String? {
        guard let target = links[path] else { return nil }
        return normalize(target.hasPrefix("/") ? target : (path as NSString).deletingLastPathComponent + "/" + target)
    }

    static let directories = ["/", "/etc", "/app", "/var", "/var/log", "/usr", "/usr/bin", "/usr/share", "/usr/share/doc", "/tmp"]

    static func normalize(_ p: String) -> String {
        var parts: [String] = []
        for s in p.split(separator: "/") {
            if s == "." { continue }
            if s == ".." { _ = parts.popLast(); continue }
            parts.append(String(s))
        }
        return "/" + parts.joined(separator: "/")
    }

    static func children(of dir: String, container c: FakeContainer) -> [(name: String, isDir: Bool)] {
        let prefix = dir == "/" ? "/" : dir + "/"
        var out: [String: Bool] = [:]
        for d in directories(for: c) where d != dir && d.hasPrefix(prefix) {
            let rest = d.dropFirst(prefix.count)
            if !rest.contains("/") { out[String(rest)] = true }
        }
        for f in files(for: c).keys where f.hasPrefix(prefix) {
            let rest = f.dropFirst(prefix.count)
            if !rest.contains("/") { out[String(rest)] = false }
        }
        for l in links.keys where l.hasPrefix(prefix) {
            let rest = l.dropFirst(prefix.count)
            if !rest.contains("/") { out[String(rest)] = false }
        }
        return out.sorted { $0.key < $1.key }.map { ($0.key, $0.value) }
    }

    static func entries(path: String, container c: FakeContainer) -> [FakeTar.Entry]? {
        let p = normalize(path)
        let all = files(for: c)
        let mtime = c.created
        let base = p == "/" ? "" : String(p.split(separator: "/").last ?? "")
        var out: [FakeTar.Entry] = []
        if let target = links[p] {
            return [FakeTar.Entry(path: base, isDirectory: false, content: [], mode: 0o777, mtime: mtime, linkName: target)]
        }
        if let f = all[p] {
            return [FakeTar.Entry(path: base, isDirectory: false, content: f, mode: 0o644, mtime: mtime)]
        }
        let dirs = directories(for: c)
        guard dirs.contains(p) else { return nil }
        let prefix = p == "/" ? "/" : p + "/"
        out.append(FakeTar.Entry(path: base.isEmpty ? "./" : base, isDirectory: true, content: [], mode: 0o755, mtime: mtime))
        for d in dirs where d != p && d.hasPrefix(prefix) {
            out.append(FakeTar.Entry(path: (base.isEmpty ? "" : base + "/") + d.dropFirst(prefix.count), isDirectory: true, content: [], mode: 0o755, mtime: mtime))
        }
        for (f, content) in all.sorted(by: { $0.key < $1.key }) where f.hasPrefix(prefix) {
            out.append(FakeTar.Entry(path: (base.isEmpty ? "" : base + "/") + f.dropFirst(prefix.count), isDirectory: false, content: content, mode: 0o644, mtime: mtime))
        }
        for (l, target) in links.sorted(by: { $0.key < $1.key }) where l.hasPrefix(prefix) {
            out.append(FakeTar.Entry(path: (base.isEmpty ? "" : base + "/") + l.dropFirst(prefix.count), isDirectory: false, content: [], mode: 0o777, mtime: mtime, linkName: target))
        }
        return out
    }
}

extension FakeTar {
    /// Whether the bytes start like a tar archive (a ustar header).
    static func isArchive(_ bytes: [UInt8]) -> Bool {
        bytes.count >= 512 && bytes[257..<262].elementsEqual("ustar".utf8)
    }

    /// The files of a tar archive by name (enough for `docker save` archives: plain files, no long names).
    static func read(_ bytes: [UInt8]) -> [String: [UInt8]] {
        var files: [String: [UInt8]] = [:]
        var offset = 0
        while offset + 512 <= bytes.count {
            let header = bytes[offset..<offset + 512]
            if header.allSatisfy({ $0 == 0 }) { break }
            let name = String(decoding: header.prefix(100).prefix { $0 != 0 }, as: UTF8.self)
            let sizeText = String(decoding: bytes[offset + 124..<offset + 136].prefix { $0 != 0 && $0 != 32 }, as: UTF8.self)
            let size = Int(sizeText, radix: 8) ?? 0
            let start = offset + 512
            guard start + size <= bytes.count else { break }
            files[name.hasPrefix("./") ? String(name.dropFirst(2)) : name] = Array(bytes[start..<start + size])
            offset = start + (size + 511) / 512 * 512
        }
        return files
    }

    /// The `RepoTags` of a `docker save` archive's manifest.json (an untagged image gives its config's id); nil when it is not one.
    static func manifestTags(_ bytes: [UInt8]) -> [String]? {
        guard isArchive(bytes), let manifest = read(bytes)["manifest.json"],
              let items = try? JSONSerialization.jsonObject(with: Data(manifest)) as? [[String: Any]], !items.isEmpty else { return nil }
        return items.flatMap { item -> [String] in
            let tags = item["RepoTags"] as? [String] ?? []
            if !tags.isEmpty { return tags }
            let config = (item["Config"] as? String ?? "").replacingOccurrences(of: ".json", with: "").split(separator: "/").last.map(String.init) ?? ""
            return ["sha256:" + config]
        }
    }

    /// The size and platform the fake's `docker save` wrote into manifest.json (`FakeSize`, `FakeArch`), so a load keeps them.
    static func manifestFacts(_ bytes: [UInt8]) -> (size: Int64?, arch: String?) {
        guard let manifest = read(bytes)["manifest.json"], let items = try? JSONSerialization.jsonObject(with: Data(manifest)) as? [[String: Any]],
              let first = items.first else { return (nil, nil) }
        return ((first["FakeSize"] as? NSNumber)?.int64Value, first["FakeArch"] as? String)
    }
}
