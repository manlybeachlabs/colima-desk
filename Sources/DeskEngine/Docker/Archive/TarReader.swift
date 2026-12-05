import Foundation

/// One entry header of a tar archive (ustar, GNU long names and pax records are understood).
struct TarEntry: Equatable, Sendable {
    enum Kind: Equatable, Sendable { case file, directory, symlink, hardlink, other }
    var name: String
    var kind: Kind
    var size: Int64
    var mode: Int
    var modified: Date
    var linkName: String
}

/// An incremental tar parser: feed it pieces of any size, it reports headers and the content bytes of each entry.
/// Content is handed on as it arrives, never collected, so a large file costs no memory here.
struct TarReader {
    enum Event: Equatable {
        case entry(TarEntry)
        case data(Data)
        case endEntry
    }

    private var buffer = Data()
    private enum State { case header, content(remaining: Int64, padding: Int), meta(remaining: Int64, padding: Int, type: UInt8), skipPadding(Int), ended }
    private var state = State.header
    private var pendingName: String?
    private var pendingLink: String?
    private var pendingPax: [String: String] = [:]
    private var metaBuffer = Data()
    private var current: TarEntry?
    private(set) var entryCount = 0

    var isFinished: Bool { if case .ended = state { return true } else { return false } }

    mutating func feed(_ data: Data) -> [Event] {
        buffer.append(data)
        var events: [Event] = []
        loop: while true {
            switch state {
            case .ended:
                buffer.removeAll()
                break loop
            case .header:
                guard buffer.count >= 512 else { break loop }
                let block = Data(buffer.prefix(512))
                buffer.removeFirst(512)
                if block.allSatisfy({ $0 == 0 }) { state = .ended; break loop }
                guard var entry = Self.parseHeader(block) else { state = .ended; break loop }
                let type = block[block.startIndex + 156]
                let padding = Int((512 - entry.size % 512) % 512)
                if type == UInt8(ascii: "L") || type == UInt8(ascii: "K") || type == UInt8(ascii: "x") {
                    metaBuffer = Data()
                    state = .meta(remaining: entry.size, padding: padding, type: type)
                    continue
                }
                if type == UInt8(ascii: "g") {
                    state = .meta(remaining: entry.size, padding: padding, type: type)
                    metaBuffer = Data()
                    continue
                }
                if let name = pendingPax["path"] ?? pendingName { entry.name = name }
                if let link = pendingPax["linkpath"] ?? pendingLink { entry.linkName = link }
                if let size = pendingPax["size"].flatMap({ Int64($0) }) { entry.size = size }
                pendingName = nil; pendingLink = nil; pendingPax = [:]
                let contentSize = entry.kind == .file ? entry.size : 0
                let pad = Int((512 - contentSize % 512) % 512)
                current = entry
                entryCount += 1
                events.append(.entry(entry))
                if contentSize == 0 {
                    events.append(.endEntry)
                    state = .header
                    // Non-file entries may still carry data blocks (rare): skip them.
                    if entry.kind != .file, entry.size > 0 { state = .content(remaining: entry.size, padding: Int((512 - entry.size % 512) % 512)); current = nil }
                } else {
                    state = .content(remaining: contentSize, padding: pad)
                }
            case .content(let remaining, let padding):
                guard !buffer.isEmpty else { break loop }
                let take = Int(min(Int64(buffer.count), remaining))
                if current != nil { events.append(.data(Data(buffer.prefix(take)))) }
                buffer.removeFirst(take)
                let left = remaining - Int64(take)
                if left == 0 {
                    if current != nil { events.append(.endEntry); current = nil }
                    state = padding > 0 ? .skipPadding(padding) : .header
                } else {
                    state = .content(remaining: left, padding: padding)
                }
            case .meta(let remaining, let padding, let type):
                guard !buffer.isEmpty || remaining == 0 else { break loop }
                let take = Int(min(Int64(buffer.count), remaining))
                metaBuffer.append(buffer.prefix(take))
                buffer.removeFirst(take)
                let left = remaining - Int64(take)
                if left > 0 { state = .meta(remaining: left, padding: padding, type: type); continue }
                switch type {
                case UInt8(ascii: "L"): pendingName = Self.cString(metaBuffer)
                case UInt8(ascii: "K"): pendingLink = Self.cString(metaBuffer)
                case UInt8(ascii: "x"): pendingPax.merge(Self.parsePax(metaBuffer)) { _, new in new }
                default: break
                }
                state = padding > 0 ? .skipPadding(padding) : .header
            case .skipPadding(let count):
                guard !buffer.isEmpty else { break loop }
                let take = min(count, buffer.count)
                buffer.removeFirst(take)
                state = take == count ? .header : .skipPadding(count - take)
            }
        }
        return events
    }

    // MARK: Header fields

    static func cString(_ data: Data) -> String {
        String(decoding: data.prefix(while: { $0 != 0 }), as: UTF8.self)
    }

    static func field(_ block: Data, _ offset: Int, _ length: Int) -> Data {
        let start = block.startIndex + offset
        return block[start..<start + length]
    }

    static func number(_ field: Data) -> Int64 {
        if let first = field.first, first & 0x80 != 0 {
            // GNU base-256 for very large sizes.
            var value = Int64(first & 0x7F)
            for byte in field.dropFirst() { value = (value << 8) | Int64(byte) }
            return value
        }
        let text = String(decoding: field.prefix(while: { $0 != 0 }), as: UTF8.self).trimmingCharacters(in: .whitespaces)
        return Int64(text, radix: 8) ?? 0
    }

    static func parseHeader(_ block: Data) -> TarEntry? {
        var name = cString(field(block, 0, 100))
        let magic = cString(field(block, 257, 6))
        if magic.hasPrefix("ustar") {
            let prefix = cString(field(block, 345, 155))
            if !prefix.isEmpty { name = prefix + "/" + name }
        }
        guard !name.isEmpty || block[block.startIndex + 156] == UInt8(ascii: "L") || block[block.startIndex + 156] == UInt8(ascii: "x") || block[block.startIndex + 156] == UInt8(ascii: "g") || block[block.startIndex + 156] == UInt8(ascii: "K") else { return nil }
        let kind: TarEntry.Kind
        switch block[block.startIndex + 156] {
        case 0, UInt8(ascii: "0"), UInt8(ascii: "7"): kind = name.hasSuffix("/") ? .directory : .file
        case UInt8(ascii: "5"): kind = .directory
        case UInt8(ascii: "2"): kind = .symlink
        case UInt8(ascii: "1"): kind = .hardlink
        default: kind = .other
        }
        return TarEntry(
            name: name, kind: kind, size: number(field(block, 124, 12)), mode: Int(number(field(block, 100, 8))),
            modified: Date(timeIntervalSince1970: TimeInterval(number(field(block, 136, 12)))), linkName: cString(field(block, 157, 100))
        )
    }

    /// Pax records: `<length> <key>=<value>\n`.
    static func parsePax(_ data: Data) -> [String: String] {
        var result: [String: String] = [:]
        var index = data.startIndex
        while index < data.endIndex {
            guard let space = data[index...].firstIndex(of: 0x20),
                  let length = Int(String(decoding: data[index..<space], as: UTF8.self)), length > 0, index + length <= data.endIndex else { break }
            let record = data[(space + 1)..<(index + length - 1)]
            if let equals = record.firstIndex(of: UInt8(ascii: "=")) {
                result[String(decoding: record[record.startIndex..<equals], as: UTF8.self)] = String(decoding: record[(equals + 1)...], as: UTF8.self)
            }
            index += length
        }
        return result
    }
}
