import Foundation

/// A small text model of terminal output (DS-REQUEST stand-in until `DeskTerminal` draws a real emulator): lines, carriage return,
/// backspace and line feed are honoured; colour and cursor sequences are dropped. Bounded to `capacity` lines.
public struct TerminalTranscript: Equatable, Sendable {
    public private(set) var lines: [String] = [""]
    var column = 0
    let capacity: Int
    private var carry: [UInt8] = []

    public init(capacity: Int = 2_000) { self.capacity = capacity }

    public var text: String { lines.joined(separator: "\n") }

    public mutating func feed(_ bytes: [UInt8]) {
        let data = carry + bytes
        carry = []
        // Keep an unfinished UTF-8 tail or escape sequence for the next chunk.
        var cut = data.count
        if let esc = data.lastIndex(of: 0x1B), data[esc...].count < 16, !Self.isComplete(data[esc...]) { cut = esc }
        var tail = cut
        while tail > 0, data[tail - 1] & 0xC0 == 0x80 { tail -= 1 }
        if tail > 0, data[tail - 1] >= 0xC0, Self.expectedLength(data[tail - 1]) > cut - (tail - 1) { cut = tail - 1 }
        carry = Array(data[cut...])
        let text = AnsiText.strip(String(decoding: data[..<cut], as: UTF8.self))
        for ch in text {
            switch ch {
            case "\n", "\r\n": newLine()
            case "\r": column = 0
            case "\u{8}": column = max(0, column - 1)
            default: put(ch)
            }
        }
    }

    private mutating func newLine() {
        lines.append("")
        column = 0
        if lines.count > capacity { lines.removeFirst(lines.count - capacity) }
    }

    private mutating func put(_ ch: Character) {
        var line = Array(lines[lines.count - 1])
        if column < line.count { line[column] = ch } else { line.append(ch) }
        column += 1
        lines[lines.count - 1] = String(line)
    }

    private static func isComplete(_ s: ArraySlice<UInt8>) -> Bool {
        guard s.count > 1 else { return false }
        let second = s[s.startIndex + 1]
        if second == 0x5B { return s.dropFirst(2).contains { (0x40...0x7E).contains($0) } }
        if second == 0x5D { return s.contains(0x07) || s.contains(0x5C) }
        return true
    }

    private static func expectedLength(_ lead: UInt8) -> Int { lead >= 0xF0 ? 4 : lead >= 0xE0 ? 3 : 2 }
}
