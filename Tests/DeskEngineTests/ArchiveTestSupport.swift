import DeskKit
import Foundation
@testable import DeskEngine

/// A transport that answers from memory, in pieces of a chosen size.
struct CannedRequester: DockerRequesting {
    var routes: [String: Result<Data, DeskError>]
    var pieceSize = 4096
    /// Counts the bytes handed out, to see that a large file is not read to the end.
    let served = Counter()

    final class Counter: @unchecked Sendable {
        private let lock = NSLock()
        private var value = 0
        var bytes: Int { lock.lock(); defer { lock.unlock() }; return value }
        func add(_ n: Int) { lock.lock(); value += n; lock.unlock() }
    }

    func get(_ suffix: String, query: [String: String]) async throws -> AsyncThrowingStream<Data, any Error> {
        let key = suffix + (query["path"].map { "?path=" + $0 } ?? "")
        guard let route = routes[key] else { throw DeskError(.containerNotFound, "Could not find the file in container x") }
        let data = try route.get()
        let size = pieceSize
        let served = self.served
        return AsyncThrowingStream { continuation in
            let task = Task {
                var offset = 0
                while offset < data.count {
                    if Task.isCancelled { break }
                    let end = min(offset + size, data.count)
                    served.add(end - offset)
                    continuation.yield(data[offset..<end])
                    offset = end
                    await Task.yield()
                }
                continuation.finish()
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}

enum TarBuilder {
    struct Item {
        var name: String
        var type: Character = "0"
        var content = Data()
        var mode = 0o644
        var link = ""
        var mtime = 1_700_000_000
    }

    static func octal(_ v: Int, _ width: Int) -> [UInt8] {
        let t = String(v, radix: 8)
        return Array((String(repeating: "0", count: max(0, width - 1 - t.count)) + t).utf8) + [0]
    }

    static func header(name: String, type: Character, size: Int, mode: Int, link: String, mtime: Int) -> Data {
        var h = [UInt8](repeating: 0, count: 512)
        func put(_ b: [UInt8], _ at: Int) { for (i, x) in b.enumerated() { h[at + i] = x } }
        put(Array(name.utf8.prefix(100)), 0)
        put(octal(mode, 8), 100); put(octal(0, 8), 108); put(octal(0, 8), 116)
        put(octal(size, 12), 124); put(octal(mtime, 12), 136)
        put([UInt8](repeating: 0x20, count: 8), 148)
        h[156] = type.asciiValue!
        put(Array(link.utf8.prefix(100)), 157)
        put(Array("ustar".utf8) + [0], 257); put(Array("00".utf8), 263)
        let sum = h.reduce(0) { $0 + Int($1) }
        put(Array(String(format: "%06o", sum).utf8) + [0, 0x20], 148)
        return Data(h)
    }

    static func pad(_ d: Data) -> Data { d + Data(repeating: 0, count: (512 - d.count % 512) % 512) }

    static func archive(_ items: [Item]) -> Data {
        var out = Data()
        for item in items {
            var name = item.name
            if name.utf8.count > 100 {
                // GNU long name entry.
                let payload = Data(name.utf8) + Data([0])
                out += header(name: "././@LongLink", type: "L", size: payload.count, mode: 0, link: "", mtime: 0) + pad(payload)
                name = String(name.prefix(50))
            }
            let isFile = item.type == "0"
            out += header(name: name, type: item.type, size: isFile ? item.content.count : 0, mode: item.mode, link: item.link, mtime: item.mtime)
            if isFile { out += pad(item.content) }
        }
        return out + Data(repeating: 0, count: 1024)
    }

    static func dir(_ name: String, mode: Int = 0o755) -> Item { Item(name: name, type: "5", mode: mode) }
    static func file(_ name: String, _ text: String, mode: Int = 0o644) -> Item { Item(name: name, content: Data(text.utf8), mode: mode) }
}

func golden(_ name: String) throws -> Data {
    let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("StatsGolden/\(name)")
    return try Data(contentsOf: url)
}
