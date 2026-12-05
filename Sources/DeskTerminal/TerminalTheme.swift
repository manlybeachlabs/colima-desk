import AppKit
import CastleDesign
import SwiftTerm
import SwiftUI

/// The terminal's colours, taken from the CastleDesign palette so the terminal follows light and dark with the rest of the window.
public struct TerminalTheme: Equatable, Sendable {
    public var background: RGB
    public var foreground: RGB
    public var cursor: RGB
    /// The 16 ANSI colours: black, red, green, yellow, blue, magenta, cyan, white, then the bright row.
    public var ansi: [RGB]

    public init(palette p: Palette) {
        func rgb(_ color: SwiftUI.Color, fallback: RGB) -> RGB { RGB(NSColor(color)) ?? fallback }
        let fallback = RGB(0.5, 0.5, 0.5)
        background = rgb(p.card, fallback: fallback)
        foreground = rgb(p.text, fallback: fallback)
        cursor = rgb(p.accent, fallback: fallback)
        let normal = [p.text3, p.redInk, p.greenInk, p.orangeInk, p.link, p.accent, p.accent, p.text2].map { rgb($0, fallback: fallback) }
        let bright = [p.text2, p.red, p.green, p.orange, p.link, p.accent, p.accent, p.text].map { rgb($0, fallback: fallback) }
        ansi = normal + bright
    }

    public static let light = TerminalTheme(palette: .light)
    public static let dark = TerminalTheme(palette: .dark)
    public static func resolve(dark: Bool) -> TerminalTheme { dark ? .dark : .light }

    var terminalColors: [SwiftTerm.Color] { ansi.map(Self.terminalColor) }

    static func terminalColor(_ c: RGB) -> SwiftTerm.Color {
        SwiftTerm.Color(red: UInt16((c.r * 65535).rounded()), green: UInt16((c.g * 65535).rounded()), blue: UInt16((c.b * 65535).rounded()))
    }

    static func nsColor(_ c: RGB) -> NSColor { NSColor(srgbRed: c.r, green: c.g, blue: c.b, alpha: 1) }
}
