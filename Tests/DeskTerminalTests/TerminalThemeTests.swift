import AppKit
import CastleDesign
import Testing
@testable import DeskTerminal

struct TerminalThemeTests {
    @Test func S11_lightTheme() {
        let t = TerminalTheme.resolve(dark: false)
        let p = Palette.light
        #expect(t.background == RGB(NSColor(p.card)))
        #expect(t.foreground == RGB(NSColor(p.text)))
        #expect(t.ansi.count == 16)
        #expect(t != TerminalTheme.dark)
    }

    @Test func S12_darkTheme() {
        for theme in [TerminalTheme.light, TerminalTheme.dark] {
            #expect(theme.foreground.contrast(with: theme.background) >= 4.5)
            // the colours people read most keep contrast too: red, green, yellow, blue
            for i in [1, 2, 3, 4] { #expect(theme.ansi[i].contrast(with: theme.background) >= 3, "ansi \(i)") }
        }
        #expect(TerminalTheme.dark.background.luminance < TerminalTheme.light.background.luminance)
    }
}
