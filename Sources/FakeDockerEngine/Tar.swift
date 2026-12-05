import Foundation

/// Builds a ustar archive from a small fake tree.
enum FakeTar {
    struct Entry {
        var path: String
        var isDirectory: Bool
        var content: [UInt8]
        var mode: Int
        var mtime: Date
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
        put(octal(e.isDirectory ? 0 : e.content.count, width: 12), at: 124)
        put(octal(Int(e.mtime.timeIntervalSince1970), width: 12), at: 136)
        put([UInt8](repeating: 0x20, count: 8), at: 148)
        h[156] = e.isDirectory ? UInt8(ascii: "5") : UInt8(ascii: "0")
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
            if !e.isDirectory {
                out += e.content
                let pad = (512 - e.content.count % 512) % 512
                out += [UInt8](repeating: 0, count: pad)
            }
        }
        out += [UInt8](repeating: 0, count: 1024)
        return out
    }
}

/// The fake file tree every container shows.
enum FakeTree {
    static func files(for c: FakeContainer) -> [String: [UInt8]] {
        [
            "/etc/hostname": Array((String(c.id.prefix(12)) + "\n").utf8),
            "/etc/hosts": Array("127.0.0.1\tlocalhost\n\(c.ip)\t\(c.id.prefix(12))\n".utf8),
            "/etc/os-release": Array("NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\n".utf8),
            "/app/index.html": Array("<!doctype html><title>\(c.name)</title><h1>Hello from \(c.name)</h1>\n".utf8),
            "/app/config.json": Array("{\"name\":\"\(c.name)\",\"debug\":false}\n".utf8),
            "/var/log/app.log": Array("started\nlistening\n".utf8),
            "/usr/share/doc/README": Array("A fake file tree.\n".utf8),
        ]
    }

    static let directories = ["/", "/etc", "/app", "/var", "/var/log", "/usr", "/usr/share", "/usr/share/doc", "/tmp"]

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
        for d in directories where d != dir && d.hasPrefix(prefix) {
            let rest = d.dropFirst(prefix.count)
            if !rest.contains("/") { out[String(rest)] = true }
        }
        for f in files(for: c).keys where f.hasPrefix(prefix) {
            let rest = f.dropFirst(prefix.count)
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
        if let f = all[p] {
            return [FakeTar.Entry(path: base, isDirectory: false, content: f, mode: 0o644, mtime: mtime)]
        }
        guard directories.contains(p) else { return nil }
        let prefix = p == "/" ? "/" : p + "/"
        out.append(FakeTar.Entry(path: base.isEmpty ? "./" : base, isDirectory: true, content: [], mode: 0o755, mtime: mtime))
        for d in directories.sorted() where d != p && d.hasPrefix(prefix) {
            out.append(FakeTar.Entry(path: (base.isEmpty ? "" : base + "/") + d.dropFirst(prefix.count), isDirectory: true, content: [], mode: 0o755, mtime: mtime))
        }
        for (f, content) in all.sorted(by: { $0.key < $1.key }) where f.hasPrefix(prefix) {
            out.append(FakeTar.Entry(path: (base.isEmpty ? "" : base + "/") + f.dropFirst(prefix.count), isDirectory: false, content: content, mode: 0o644, mtime: mtime))
        }
        return out
    }
}
