// Copyright (c) 2026 Miro Hudak. MIT License. From colima-desktop (github.com/mx0r/colima-desktop), adapted for Colima Desk.
import Foundation

/// Colour codes in log text (`ESC [ 32 m`). Adapted from colima-desktop's `TerminalEscapes` (MIT): `strip` removes every escape sequence;
/// `runs` keeps the colour of the basic SGR codes so the view can draw them in the design's colours.
public enum AnsiText {
    public enum Colour: Equatable, Sendable { case red, green, yellow, blue, magenta, cyan, grey }

    public struct Run: Equatable, Sendable {
        public var text: String
        public var colour: Colour?
        public var bold: Bool
        public init(_ text: String, colour: Colour? = nil, bold: Bool = false) { self.text = text; self.colour = colour; self.bold = bold }
    }

    private static let escape: Unicode.Scalar = "\u{1B}"
    private static let bell: Unicode.Scalar = "\u{07}"
    private static let csi8: Unicode.Scalar = "\u{9B}"

    /// The text without escape sequences: CSI, OSC (ended by BEL or `ESC \`), short ESC sequences and bells. Text with none is returned as it is.
    public static func strip(_ text: String) -> String {
        guard text.unicodeScalars.contains(where: { $0 == escape || $0 == csi8 || $0 == bell }) else { return text }
        return runs(text).map(\.text).joined()
    }

    /// The text cut into runs of one colour. Unknown sequences are dropped; `0` and `39` reset.
    public static func runs(_ text: String) -> [Run] {
        let scalars = Array(text.unicodeScalars)
        guard scalars.contains(where: { $0 == escape || $0 == csi8 || $0 == bell }) else { return [Run(text)] }
        var result: [Run] = []
        var current = String.UnicodeScalarView()
        var colour: Colour?
        var bold = false
        func flush() {
            if !current.isEmpty { result.append(Run(String(current), colour: colour, bold: bold)); current = String.UnicodeScalarView() }
        }
        var i = 0
        while i < scalars.count {
            let s = scalars[i]; i += 1
            switch s {
            case escape:
                guard i < scalars.count else { break }
                let next = scalars[i]; i += 1
                switch next {
                case "[":
                    let (params, final) = readCSI(scalars, &i)
                    if final == "m" {
                        flush()
                        apply(params, &colour, &bold)
                    }
                case "]":
                    while i < scalars.count {
                        let c = scalars[i]; i += 1
                        if c == bell { break }
                        if c == escape { if i < scalars.count, scalars[i] == "\\" { i += 1 }; break }
                    }
                default:
                    var final = next
                    while (0x20...0x2F).contains(final.value), i < scalars.count { final = scalars[i]; i += 1 }
                }
            case csi8:
                let (params, final) = readCSI(scalars, &i)
                if final == "m" { flush(); apply(params, &colour, &bold) }
            case bell:
                break
            default:
                current.append(s)
            }
        }
        flush()
        return result.isEmpty ? [Run("")] : result
    }

    private static func readCSI(_ scalars: [Unicode.Scalar], _ i: inout Int) -> (String, Unicode.Scalar?) {
        var params = String.UnicodeScalarView()
        while i < scalars.count, (0x30...0x3F).contains(scalars[i].value) { params.append(scalars[i]); i += 1 }
        while i < scalars.count, (0x20...0x2F).contains(scalars[i].value) { i += 1 }
        var final: Unicode.Scalar?
        if i < scalars.count, (0x40...0x7E).contains(scalars[i].value) { final = scalars[i]; i += 1 }
        return (String(params), final)
    }

    private static func apply(_ params: String, _ colour: inout Colour?, _ bold: inout Bool) {
        let codes = params.isEmpty ? [0] : params.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
        var k = 0
        while k < codes.count {
            let c = codes[k]
            switch c {
            case 0: colour = nil; bold = false
            case 1: bold = true
            case 22: bold = false
            case 30, 90: colour = .grey
            case 31, 91: colour = .red
            case 32, 92: colour = .green
            case 33, 93: colour = .yellow
            case 34, 94: colour = .blue
            case 35, 95: colour = .magenta
            case 36, 96: colour = .cyan
            case 37, 97, 39: colour = nil
            case 38, 48:
                // 38;5;n or 38;2;r;g;b: skip the arguments, keep the colour unchanged.
                if k + 1 < codes.count { k += codes[k + 1] == 5 ? 2 : (codes[k + 1] == 2 ? 4 : 1) }
            default: break
            }
            k += 1
        }
    }
}
